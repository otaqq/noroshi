//! Watching one mailbox: fetch messages newer than the last processed UID,
//! hand each to a [`Handler`], then wait with IDLE; reconnect with backoff on errors.
//!
//! The mailbox is never marked as read: bodies are fetched with `BODY.PEEK[]`.
//! Progress is the last processed UID together with UIDVALIDITY, kept in a
//! [`StateStore`] so a restart neither drops nor repeats messages.

use std::collections::HashMap;
use std::convert::Infallible;
use std::fmt::Debug;
use std::future::Future;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_imap::types::{NameAttribute, UnsolicitedResponse};
use async_imap::{Client, Session};
use futures_util::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use crate::config::{DeleteAction, Mailbox};
use crate::status::MailboxStatus;

/// At most this many bytes of a message are fetched (alerts are small; attachments are not needed).
pub const MAX_FETCH_BYTES: u32 = 1024 * 1024;

/// Timing of the watch loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOptions {
    /// How long one IDLE lasts before it is re-issued. Well under the 29 minutes
    /// RFC 2177 allows, because NAT gateways drop idle TCP connections much
    /// sooner (AWS NAT Gateway after 350 s); a dead connection is then noticed
    /// within this time instead of half an hour.
    pub idle_reissue: Duration,
    /// Timeout for connecting and for each IMAP command other than IDLE.
    pub command_timeout: Duration,
    /// First reconnect delay; doubles up to `backoff_max`, resets after a successful SELECT.
    pub backoff_min: Duration,
    pub backoff_max: Duration,
}

impl Default for WatchOptions {
    fn default() -> Self {
        WatchOptions {
            idle_reissue: Duration::from_secs(5 * 60),
            command_timeout: Duration::from_secs(60),
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(5 * 60),
        }
    }
}

/// Progress for one mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MailboxState {
    pub uid_validity: u32,
    /// The highest UID already handed to the handler.
    pub last_uid: u32,
}

/// Where [`MailboxState`] is kept, by mailbox name.
pub trait StateStore: Send + Sync {
    fn load(&self, mailbox: &str) -> Option<MailboxState>;
    fn save(&self, mailbox: &str, state: MailboxState) -> io::Result<()>;
}

/// A [`StateStore`] in memory: progress is lost on restart.
#[derive(Debug, Default)]
pub struct MemoryStateStore(Mutex<HashMap<String, MailboxState>>);

impl StateStore for MemoryStateStore {
    fn load(&self, mailbox: &str) -> Option<MailboxState> {
        self.0.lock().unwrap().get(mailbox).copied()
    }

    fn save(&self, mailbox: &str, state: MailboxState) -> io::Result<()> {
        self.0.lock().unwrap().insert(mailbox.to_string(), state);
        Ok(())
    }
}

/// One new message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    pub mailbox: String,
    pub uid_validity: u32,
    pub uid: u32,
    /// The raw RFC 5322 message, at most [`MAX_FETCH_BYTES`].
    pub raw: Vec<u8>,
}

/// Receives new messages. Returns what to do with the message afterwards.
pub trait Handler: Send + Sync {
    fn handle(&self, message: Incoming) -> impl Future<Output = Option<DeleteAction>> + Send;
}

/// Opens the byte stream an IMAP session runs over.
pub trait Connector: Send + Sync {
    type Stream: AsyncRead + AsyncWrite + Unpin + Debug + Send;
    fn connect(
        &self,
        host: &str,
        port: u16,
    ) -> impl Future<Output = io::Result<Self::Stream>> + Send;
}

/// Implicit TLS (port 993), verified against the bundled roots.
#[derive(Clone)]
pub struct TlsConnector(tokio_rustls::TlsConnector);

impl TlsConnector {
    pub fn new() -> Result<TlsConnector, rustls::Error> {
        let config = noroshi_core::tls::client_config()?;
        Ok(TlsConnector(tokio_rustls::TlsConnector::from(Arc::new(
            config,
        ))))
    }
}

impl Connector for TlsConnector {
    type Stream = tokio_rustls::client::TlsStream<TcpStream>;

    async fn connect(&self, host: &str, port: u16) -> io::Result<Self::Stream> {
        let name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let tcp = TcpStream::connect((host, port)).await?;
        self.0.connect(name, tcp).await
    }
}

/// Why a session ended.
#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error("cannot connect: {0}")]
    Connect(io::Error),
    #[error("login failed: {0}")]
    Login(String),
    #[error("{0}: {text}", text = imap_error_text(.1))]
    Imap(&'static str, async_imap::error::Error),
    #[error("{0} timed out")]
    Timeout(&'static str),
    #[error("the server reported no UIDVALIDITY for the folder")]
    NoUidValidity,
    #[error("cannot save the state: {0}")]
    State(io::Error),
    #[error("the folder's UIDVALIDITY changed, so the message cannot be found by its UID")]
    UidValidityChanged,
    #[error("message UID {0} is no longer in the folder")]
    Gone(u32),
}

/// An IMAP error for people: for NO/BAD answers only the server's text.
fn imap_error_text(e: &async_imap::error::Error) -> String {
    match e {
        async_imap::error::Error::No(msg) => format!("the server said NO: {}", server_text(msg)),
        async_imap::error::Error::Bad(msg) => format!("the server said BAD: {}", server_text(msg)),
        other => other.to_string(),
    }
}

/// async-imap reports NO/BAD as `code: …, info: Some("text")` (login) or
/// `outcome: Outcome { code: …, information: Some("text") }` (other
/// commands); keeps `text`, unescaped.
fn server_text(msg: &str) -> String {
    for prefix in ["information: Some(\"", "info: Some(\""] {
        let Some((_, rest)) = msg.split_once(prefix) else {
            continue;
        };
        let mut text = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return text,
                '\\' => match chars.next() {
                    Some('n' | 'r' | 't') => text.push(' '),
                    Some(escaped) => text.push(escaped),
                    None => break,
                },
                c => text.push(c),
            }
        }
    }
    msg.to_string()
}

/// Watches `mailbox` forever: reconnects with backoff whenever a session ends.
/// Progress is reported to `status`. Stop it by dropping or aborting the future.
pub async fn watch<C: Connector, H: Handler, S: StateStore>(
    mailbox: &Mailbox,
    connector: &C,
    handler: &H,
    state: &S,
    status: &MailboxStatus,
    opts: &WatchOptions,
) {
    let mut backoff = opts.backoff_min;
    loop {
        let mut selected = false;
        status.connecting();
        let err = match session(
            mailbox,
            connector,
            handler,
            state,
            status,
            opts,
            &mut selected,
        )
        .await
        {
            Ok(never) => match never {},
            Err(e) => e,
        };
        if selected {
            backoff = opts.backoff_min;
        }
        tracing::warn!(mailbox = %mailbox.name, error = %err, retry_in = ?backoff, "IMAP session ended");
        status.ended(err.to_string(), backoff);
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(opts.backoff_max);
    }
}

/// Runs `fut` with the command timeout and names the command in errors.
async fn command<T>(
    what: &'static str,
    timeout: Duration,
    fut: impl Future<Output = async_imap::error::Result<T>>,
) -> Result<T, WatchError> {
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| WatchError::Timeout(what))?
        .map_err(|e| WatchError::Imap(what, e))
}

/// Connects, reads the greeting and logs in.
async fn open<C: Connector>(
    mailbox: &Mailbox,
    connector: &C,
    t: Duration,
) -> Result<Session<C::Stream>, WatchError> {
    let stream = tokio::time::timeout(t, connector.connect(&mailbox.host, mailbox.port))
        .await
        .map_err(|_| WatchError::Timeout("connect"))?
        .map_err(WatchError::Connect)?;
    let mut client = Client::new(stream);
    tokio::time::timeout(t, client.read_response())
        .await
        .map_err(|_| WatchError::Timeout("greeting"))?
        .map_err(WatchError::Connect)?
        .ok_or_else(|| WatchError::Connect(io::ErrorKind::UnexpectedEof.into()))?;
    tokio::time::timeout(
        t,
        client.login(&mailbox.username, mailbox.password.expose()),
    )
    .await
    .map_err(|_| WatchError::Timeout("login"))?
    .map_err(|(e, _)| WatchError::Login(imap_error_text(&e)))
}

/// Whether the server has IDLE, and what it offers for deleting.
async fn capabilities<T>(
    session: &mut Session<T>,
    t: Duration,
) -> Result<(bool, DeleteSupport), WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let caps = command("CAPABILITY", t, session.capabilities()).await?;
    let support = DeleteSupport {
        trash: find_trash(session, t).await?,
        can_move: caps.has_str("MOVE"),
        uidplus: caps.has_str("UIDPLUS"),
    };
    Ok((caps.has_str("IDLE"), support))
}

/// What a server offers, as seen by [`probe`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// IDLE (RFC 2177); without it the folder is polled.
    pub idle: bool,
    pub delete: DeleteSupport,
    /// Number of messages in the folder.
    pub exists: u32,
}

/// Connects, logs in and opens the folder read-only (EXAMINE), then logs out.
/// Changes nothing; used by `noroshi check`.
pub async fn probe<C: Connector>(
    mailbox: &Mailbox,
    connector: &C,
    timeout: Duration,
) -> Result<ServerInfo, WatchError> {
    let mut session = open(mailbox, connector, timeout).await?;
    let (idle, delete) = capabilities(&mut session, timeout).await?;
    let info = command("EXAMINE", timeout, session.examine(&mailbox.folder)).await?;
    // The answers are in; a failed LOGOUT does not change them.
    let _ = tokio::time::timeout(timeout, session.logout()).await;
    Ok(ServerInfo {
        idle,
        delete,
        exists: info.exists,
    })
}

/// Fetches message `uid` once more in a session of its own, hands it to
/// `handler` and carries out the delete action the handler returns: a resend
/// from the web UI. Fails when the folder's UIDVALIDITY is no longer
/// `uid_validity` or the message is gone.
pub async fn refetch<C: Connector, H: Handler>(
    mailbox: &Mailbox,
    connector: &C,
    handler: &H,
    uid_validity: u32,
    uid: u32,
    timeout: Duration,
) -> Result<(), WatchError> {
    let mut session = open(mailbox, connector, timeout).await?;
    let result = refetch_in(&mut session, mailbox, handler, uid_validity, uid, timeout).await;
    let _ = tokio::time::timeout(timeout, session.logout()).await;
    result
}

async fn refetch_in<T, H: Handler>(
    session: &mut Session<T>,
    mailbox: &Mailbox,
    handler: &H,
    uid_validity: u32,
    uid: u32,
    t: Duration,
) -> Result<(), WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let (_, support) = capabilities(session, t).await?;
    let info = command("SELECT", t, session.select(&mailbox.folder)).await?;
    if info.uid_validity != Some(uid_validity) {
        return Err(WatchError::UidValidityChanged);
    }
    let raw = fetch_raw(session, uid, t)
        .await?
        .ok_or(WatchError::Gone(uid))?;
    let message = Incoming {
        mailbox: mailbox.name.clone(),
        uid_validity,
        uid,
        raw,
    };
    if let Some(action) = handler.handle(message).await {
        delete(session, mailbox, &support, uid, action, t).await?;
    }
    Ok(())
}

/// The raw message `uid` (at most [`MAX_FETCH_BYTES`]), without setting
/// `\Seen`; `None` when it is not in the folder.
async fn fetch_raw<T>(
    session: &mut Session<T>,
    uid: u32,
    t: Duration,
) -> Result<Option<Vec<u8>>, WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let items = format!("(UID BODY.PEEK[]<0.{MAX_FETCH_BYTES}>)");
    let fetched: Vec<_> = command("UID FETCH", t, async {
        session
            .uid_fetch(uid.to_string(), &items)
            .await?
            .try_collect()
            .await
    })
    .await?;
    Ok(fetched
        .iter()
        .find(|f| f.uid == Some(uid))
        .and_then(|f| f.body())
        .map(<[u8]>::to_vec))
}

/// One connection: connect, log in, select, then fetch and IDLE until an error.
async fn session<C: Connector, H: Handler, S: StateStore>(
    mailbox: &Mailbox,
    connector: &C,
    handler: &H,
    state: &S,
    status: &MailboxStatus,
    opts: &WatchOptions,
    selected: &mut bool,
) -> Result<Infallible, WatchError> {
    let t = opts.command_timeout;
    let mut session = open(mailbox, connector, t).await?;

    let (has_idle, support) = capabilities(&mut session, t).await?;
    let info = command("SELECT", t, session.select(&mailbox.folder)).await?;
    let uid_validity = info.uid_validity.ok_or(WatchError::NoUidValidity)?;
    let uid_next = match info.uid_next {
        Some(n) => n,
        None => {
            let uids = command("UID SEARCH", t, session.uid_search("ALL")).await?;
            uids.into_iter().max().unwrap_or(0) + 1
        }
    };
    *selected = true;

    let mut progress = match state.load(&mailbox.name) {
        Some(s) if s.uid_validity == uid_validity => s,
        previous => {
            if previous.is_some() {
                tracing::warn!(mailbox = %mailbox.name, "UIDVALIDITY changed; starting from new mail");
            }
            let fresh = MailboxState {
                uid_validity,
                last_uid: uid_next.saturating_sub(1),
            };
            state
                .save(&mailbox.name, fresh)
                .map_err(WatchError::State)?;
            fresh
        }
    };
    tracing::info!(mailbox = %mailbox.name, folder = %mailbox.folder, idle = has_idle, last_uid = progress.last_uid, "watching");
    status.watching(has_idle, progress.last_uid);

    loop {
        // Anything queued so far is covered by the fetch below.
        while session.unsolicited_responses.try_recv().is_ok() {}
        fetch_new(
            &mut session,
            mailbox,
            handler,
            state,
            &support,
            &mut progress,
            t,
        )
        .await?;
        status.handled(progress.last_uid);

        if !has_idle {
            tokio::time::sleep(mailbox.poll_interval).await;
            command("NOOP", t, session.noop()).await?;
            status.responded();
            continue;
        }

        let unsolicited = session.unsolicited_responses.clone();
        let mut idle = session.idle();
        command("IDLE", t, idle.init()).await?;
        // New mail may have been announced between the fetch and IDLE; if so, skip the wait.
        let mut pending = false;
        while let Ok(r) = unsolicited.try_recv() {
            pending |= matches!(r, UnsolicitedResponse::Exists(_));
        }
        if !pending {
            let (wait, _stop) = idle.wait_with_timeout(opts.idle_reissue);
            wait.await.map_err(|e| WatchError::Imap("IDLE", e))?;
        }
        session = command("DONE", t, idle.done()).await?;
        status.responded();
    }
}

/// Hands every message newer than `progress.last_uid` to the handler, oldest first,
/// saving progress after each one and then carrying out the handler's delete action.
async fn fetch_new<T, H: Handler, S: StateStore>(
    session: &mut Session<T>,
    mailbox: &Mailbox,
    handler: &H,
    state: &S,
    support: &DeleteSupport,
    progress: &mut MailboxState,
    t: Duration,
) -> Result<(), WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    // `n:*` always includes the highest UID, even when it is below n, so filter.
    let query = format!("UID {}:*", progress.last_uid + 1);
    let mut uids: Vec<u32> = command("UID SEARCH", t, session.uid_search(&query))
        .await?
        .into_iter()
        .filter(|&uid| uid > progress.last_uid)
        .collect();
    uids.sort_unstable();

    for uid in uids {
        let action = match fetch_raw(session, uid, t).await? {
            Some(raw) => {
                let message = Incoming {
                    mailbox: mailbox.name.clone(),
                    uid_validity: progress.uid_validity,
                    uid,
                    raw,
                };
                handler.handle(message).await
            }
            // Expunged by someone else in the meantime.
            None => {
                tracing::debug!(mailbox = %mailbox.name, uid, "message vanished before fetch");
                None
            }
        };
        // Save first: if deleting fails or the connection drops now, the
        // message stays in the mailbox but is not notified a second time.
        progress.last_uid = uid;
        state
            .save(&mailbox.name, *progress)
            .map_err(WatchError::State)?;
        if let Some(action) = action {
            delete(session, mailbox, support, uid, action, t).await?;
        }
    }
    Ok(())
}

/// What the server offers for deleting, looked up once per session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteSupport {
    /// The folder with the SPECIAL-USE attribute `\Trash` (RFC 6154), if any.
    pub trash: Option<String>,
    /// `MOVE` (RFC 6851).
    pub can_move: bool,
    /// `UIDPLUS` (RFC 4315), for `UID EXPUNGE`.
    pub uidplus: bool,
}

/// Why a delete action cannot be carried out on a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DeleteProblem {
    #[error("no folder has the SPECIAL-USE attribute \\Trash")]
    NoTrashFolder,
    #[error("the watched folder is the trash folder")]
    WatchingTrash,
    #[error("the server has neither MOVE nor UIDPLUS")]
    NoMoveOrUidplus,
    #[error("the server lacks UIDPLUS, needed to expunge one message")]
    NoUidplus,
}

impl DeleteSupport {
    /// Whether `action` can be carried out on messages in `folder`.
    pub fn check(&self, action: DeleteAction, folder: &str) -> Result<(), DeleteProblem> {
        match action {
            DeleteAction::Trash => match &self.trash {
                None => Err(DeleteProblem::NoTrashFolder),
                Some(trash) if trash == folder => Err(DeleteProblem::WatchingTrash),
                Some(_) if self.can_move || self.uidplus => Ok(()),
                Some(_) => Err(DeleteProblem::NoMoveOrUidplus),
            },
            DeleteAction::Expunge if self.uidplus => Ok(()),
            DeleteAction::Expunge => Err(DeleteProblem::NoUidplus),
        }
    }
}

/// Finds the trash folder by its SPECIAL-USE attribute; its name is localized,
/// so it is never guessed.
async fn find_trash<T>(session: &mut Session<T>, t: Duration) -> Result<Option<String>, WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let names: Vec<_> = command("LIST", t, async {
        session.list(Some(""), Some("*")).await?.try_collect().await
    })
    .await?;
    Ok(names
        .iter()
        .find(|n| n.attributes().contains(&NameAttribute::Trash))
        .map(|n| n.name().to_string()))
}

/// Carries out a rule's delete action on one message. A refusal by the server
/// (NO/BAD) or a missing capability is logged and the message is left in
/// place; connection errors end the session as usual.
async fn delete<T>(
    session: &mut Session<T>,
    mailbox: &Mailbox,
    support: &DeleteSupport,
    uid: u32,
    action: DeleteAction,
    t: Duration,
) -> Result<(), WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let name = mailbox.name.as_str();
    if let Err(problem) = support.check(action, &mailbox.folder) {
        if problem == DeleteProblem::WatchingTrash {
            tracing::warn!(mailbox = name, uid, ?action, reason = %problem, "cannot delete; message left in place");
        } else {
            tracing::error!(mailbox = name, uid, ?action, reason = %problem, "cannot delete; message left in place");
        }
        return Ok(());
    }
    let uid_set = uid.to_string();
    let result = match (action, &support.trash) {
        (DeleteAction::Trash, Some(trash)) if support.can_move => {
            command("UID MOVE", t, session.uid_mv(&uid_set, trash)).await
        }
        (DeleteAction::Trash, Some(trash)) => {
            match command("UID COPY", t, session.uid_copy(&uid_set, trash)).await {
                Ok(()) => expunge_one(session, &uid_set, t).await,
                Err(e) => Err(e),
            }
        }
        // `check` rules out a missing trash folder.
        (DeleteAction::Trash, None) => return Ok(()),
        (DeleteAction::Expunge, _) => expunge_one(session, &uid_set, t).await,
    };
    match result {
        Ok(()) => {
            tracing::info!(mailbox = name, uid, ?action, "deleted");
            Ok(())
        }
        Err(WatchError::Imap(
            what,
            async_imap::error::Error::No(msg) | async_imap::error::Error::Bad(msg),
        )) => {
            tracing::error!(mailbox = name, uid, ?action, command = what, reason = %server_text(&msg), "the server refused to delete; message left in place");
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Sets `\Deleted` on one UID and expunges only that UID, so messages another
/// client has marked `\Deleted` are left alone.
async fn expunge_one<T>(
    session: &mut Session<T>,
    uid_set: &str,
    t: Duration,
) -> Result<(), WatchError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let _: Vec<_> = command("UID STORE", t, async {
        session
            .uid_store(uid_set, "+FLAGS.SILENT (\\Deleted)")
            .await?
            .try_collect()
            .await
    })
    .await?;
    let _: Vec<_> = command("UID EXPUNGE", t, async {
        session.uid_expunge(uid_set).await?.try_collect().await
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The ignored tests need an IMAP server without TLS that accepts any user with
    //! the password "pw" and has a SPECIAL-USE \\Trash folder: the Dovecot
    //! container described under "IMAP tests" in the development docs.
    //! Run with `cargo test -- --ignored`.

    use super::*;
    use crate::status::Connection;
    use noroshi_core::Secret;
    use std::sync::atomic::{AtomicU32, Ordering};
    use tokio::sync::mpsc;

    struct PlainConnector;

    impl Connector for PlainConnector {
        type Stream = TcpStream;
        async fn connect(&self, host: &str, port: u16) -> io::Result<TcpStream> {
            TcpStream::connect((host, port)).await
        }
    }

    /// Passes messages to the test and answers every one with the same action.
    struct Collect(mpsc::UnboundedSender<Incoming>, Option<DeleteAction>);

    impl Handler for Collect {
        async fn handle(&self, message: Incoming) -> Option<DeleteAction> {
            self.0.send(message).unwrap();
            self.1
        }
    }

    fn server() -> (String, u16) {
        let addr = std::env::var("NOROSHI_TEST_IMAP").unwrap_or_else(|_| "127.0.0.1:3143".into());
        let (host, port) = addr.rsplit_once(':').expect("host:port");
        (host.to_string(), port.parse().expect("port"))
    }

    /// A fresh account per test, so tests do not see each other's mail.
    fn mailbox() -> Mailbox {
        static N: AtomicU32 = AtomicU32::new(0);
        let (host, port) = server();
        let user = format!(
            "t{}-{}@example.com",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        );
        Mailbox {
            name: "test".into(),
            host,
            port,
            username: user,
            password: Secret::new("pw"),
            folder: "INBOX".into(),
            poll_interval: Duration::from_secs(60),
        }
    }

    async fn login(m: &Mailbox) -> Session<TcpStream> {
        let mut client = Client::new(TcpStream::connect((m.host.as_str(), m.port)).await.unwrap());
        client.read_response().await.unwrap();
        client
            .login(&m.username, m.password.expose())
            .await
            .map_err(|(e, _)| e)
            .unwrap()
    }

    async fn append(m: &Mailbox, subject: &str) {
        let mut s = login(m).await;
        let raw = format!(
            "From: alert@example.com\r\nTo: {}\r\nSubject: {subject}\r\n\r\nbody of {subject}\r\n",
            m.username
        );
        s.append("INBOX", None, None, raw).await.unwrap();
        s.logout().await.unwrap();
    }

    async fn uid_validity(m: &Mailbox) -> u32 {
        let mut s = login(m).await;
        let v = s.select("INBOX").await.unwrap().uid_validity.unwrap();
        s.logout().await.unwrap();
        v
    }

    fn opts() -> WatchOptions {
        WatchOptions {
            backoff_min: Duration::from_millis(100),
            backoff_max: Duration::from_millis(500),
            command_timeout: Duration::from_secs(10),
            ..WatchOptions::default()
        }
    }

    type Started = (
        tokio::task::JoinHandle<()>,
        mpsc::UnboundedReceiver<Incoming>,
    );

    fn start(m: &Mailbox, state: Arc<MemoryStateStore>) -> Started {
        start_with(m, state, None)
    }

    fn start_with(
        m: &Mailbox,
        state: Arc<MemoryStateStore>,
        action: Option<DeleteAction>,
    ) -> Started {
        let (tx, rx) = mpsc::unbounded_channel();
        let m = m.clone();
        let task = tokio::spawn(async move {
            watch(
                &m,
                &PlainConnector,
                &Collect(tx, action),
                state.as_ref(),
                &MailboxStatus::new(&m),
                &opts(),
            )
            .await;
        });
        (task, rx)
    }

    /// Subjects in `folder`, in UID order.
    async fn subjects_in(m: &Mailbox, folder: &str) -> Vec<String> {
        let mut s = login(m).await;
        s.select(folder).await.unwrap();
        let fetched: Vec<_> = s
            .uid_fetch("1:*", "(UID BODY.PEEK[HEADER.FIELDS (SUBJECT)])")
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        s.logout().await.unwrap();
        let mut out: Vec<(u32, String)> = fetched
            .iter()
            .filter_map(|f| {
                let header = String::from_utf8_lossy(f.header()?).to_string();
                let subject = header.trim().strip_prefix("Subject: ")?.to_string();
                Some((f.uid?, subject))
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, s)| s).collect()
    }

    /// Polls until `check` holds, for at most 10 s.
    async fn eventually<F, Fut>(what: &str, mut check: F)
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = bool>,
    {
        for _ in 0..100 {
            if check().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("timed out waiting for: {what}");
    }

    async fn next(rx: &mut mpsc::UnboundedReceiver<Incoming>) -> Incoming {
        tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("no message within 10 s")
            .unwrap()
    }

    async fn wait_until_watching(state: &MemoryStateStore, name: &str) {
        for _ in 0..100 {
            if state.load(name).is_some() {
                // The state is saved just before the first fetch; give IDLE a moment to start.
                tokio::time::sleep(Duration::from_millis(300)).await;
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("watcher did not start");
    }

    /// Answers one client as an empty mailbox on a server without IDLE, and
    /// reports every NOOP.
    async fn serve_without_idle(
        listener: tokio::net::TcpListener,
        noops: mpsc::UnboundedSender<()>,
    ) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        write.write_all(b"* OK ready\r\n").await.unwrap();
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let (tag, command) = line.split_once(' ').unwrap();
            let data = match command.split(' ').next().unwrap() {
                "CAPABILITY" => "* CAPABILITY IMAP4rev1\r\n",
                "SELECT" => "* 0 EXISTS\r\n* OK [UIDVALIDITY 1] ok\r\n* OK [UIDNEXT 1] ok\r\n",
                "UID" => "* SEARCH\r\n",
                "NOOP" => {
                    let _ = noops.send(());
                    ""
                }
                _ => "",
            };
            let answer = format!("{data}{tag} OK done\r\n");
            write.write_all(answer.as_bytes()).await.unwrap();
        }
    }

    #[tokio::test]
    async fn without_idle_the_folder_is_polled_at_the_mailbox_interval() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let m = Mailbox {
            host: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            poll_interval: Duration::from_millis(100),
            ..mailbox()
        };
        let (tx, mut noops) = mpsc::unbounded_channel();
        let server = tokio::spawn(serve_without_idle(listener, tx));
        let begun = std::time::Instant::now();
        let (task, _rx) = start(&m, Arc::default());
        for _ in 0..3 {
            tokio::time::timeout(Duration::from_secs(5), noops.recv())
                .await
                .expect("polled in time")
                .unwrap();
        }
        assert!(begun.elapsed() >= Duration::from_millis(300));
        task.abort();
        server.abort();
    }

    #[tokio::test]
    async fn status_shows_retrying_with_the_error_when_the_server_refuses() {
        // A port nobody listens on
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let m = Mailbox {
            host: "127.0.0.1".into(),
            port,
            ..mailbox()
        };
        let status = Arc::new(MailboxStatus::new(&m));
        let task = tokio::spawn({
            let (m, status) = (m.clone(), status.clone());
            async move {
                let state = MemoryStateStore::default();
                watch(
                    &m,
                    &PlainConnector,
                    &Collect(mpsc::unbounded_channel().0, None),
                    &state,
                    &status,
                    &opts(),
                )
                .await
            }
        });
        eventually("the status shows the failed session", || async {
            matches!(status.view().connection, Connection::Retrying { .. })
        })
        .await;
        task.abort();
        let Connection::Retrying { error, .. } = status.view().connection else {
            unreachable!()
        };
        assert!(error.starts_with("cannot connect:"), "{error}");
        assert_eq!(status.view().idle, None);
    }

    #[tokio::test]
    #[ignore]
    async fn status_follows_the_session_and_the_handled_uids() {
        let m = mailbox();
        append(&m, "old").await;
        let status = Arc::new(MailboxStatus::new(&m));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let task = tokio::spawn({
            let (m, status) = (m.clone(), status.clone());
            async move {
                let state = MemoryStateStore::default();
                watch(
                    &m,
                    &PlainConnector,
                    &Collect(tx, None),
                    &state,
                    &status,
                    &opts(),
                )
                .await
            }
        });
        eventually("the status shows the folder watched", || async {
            status.view().connection == Connection::Watching
        })
        .await;
        let v = status.view();
        assert_eq!((v.idle, v.last_uid), (Some(true), Some(1)));
        let watched_at = v.last_response.unwrap();

        append(&m, "new").await;
        assert_eq!(next(&mut rx).await.uid, 2);
        eventually("the status shows the new UID", || async {
            status.view().last_uid == Some(2)
        })
        .await;
        eventually("the IDLE ended by the new mail is a response", || async {
            status.view().last_response.unwrap() > watched_at
        })
        .await;
        task.abort();
    }

    fn subject_of(m: &Incoming) -> String {
        let text = String::from_utf8_lossy(&m.raw);
        text.lines()
            .find_map(|l| l.strip_prefix("Subject: "))
            .unwrap_or_default()
            .to_string()
    }

    #[test]
    fn server_text_keeps_only_what_the_server_said() {
        assert_eq!(
            server_text(
                r#"code: None, info: Some("[AUTHENTICATIONFAILED] Invalid \"x\" (Failure)")"#
            ),
            r#"[AUTHENTICATIONFAILED] Invalid "x" (Failure)"#
        );
        assert_eq!(
            server_text(
                r#"outcome: Outcome { code: None, information: Some("[NONEXISTENT] Unknown Mailbox: \"x\" (Failure)") }"#
            ),
            r#"[NONEXISTENT] Unknown Mailbox: "x" (Failure)"#
        );
        assert_eq!(server_text("something else"), "something else");
    }

    #[tokio::test]
    #[ignore]
    async fn probe_reports_what_the_server_said_about_a_missing_folder() {
        let m = Mailbox {
            folder: "Nope".into(),
            ..mailbox()
        };
        let err = probe(&m, &PlainConnector, Duration::from_secs(10))
            .await
            .unwrap_err();
        let text = err.to_string();
        assert!(text.starts_with("EXAMINE: the server said NO: "), "{text}");
        assert!(!text.contains("Outcome"), "{text}");
        assert!(text.contains("Nope"), "{text}");
    }

    #[test]
    fn delete_support_check_names_what_is_missing() {
        let full = DeleteSupport {
            trash: Some("Trash".into()),
            can_move: true,
            uidplus: true,
        };
        assert_eq!(full.check(DeleteAction::Trash, "INBOX"), Ok(()));
        assert_eq!(full.check(DeleteAction::Expunge, "INBOX"), Ok(()));
        assert_eq!(
            full.check(DeleteAction::Trash, "Trash"),
            Err(DeleteProblem::WatchingTrash)
        );

        let copy_only = DeleteSupport {
            can_move: false,
            ..full.clone()
        };
        assert_eq!(copy_only.check(DeleteAction::Trash, "INBOX"), Ok(()));

        let bare = DeleteSupport::default();
        assert_eq!(
            bare.check(DeleteAction::Trash, "INBOX"),
            Err(DeleteProblem::NoTrashFolder)
        );
        assert_eq!(
            bare.check(DeleteAction::Expunge, "INBOX"),
            Err(DeleteProblem::NoUidplus)
        );
        let trash_only = DeleteSupport {
            trash: Some("Trash".into()),
            ..DeleteSupport::default()
        };
        assert_eq!(
            trash_only.check(DeleteAction::Trash, "INBOX"),
            Err(DeleteProblem::NoMoveOrUidplus)
        );
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn probe_reports_what_the_server_offers_and_changes_nothing() {
        let m = mailbox();
        append(&m, "one").await;
        append(&m, "two").await;

        let info = probe(&m, &PlainConnector, Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(
            info,
            ServerInfo {
                idle: true,
                delete: DeleteSupport {
                    trash: Some("Trash".into()),
                    can_move: true,
                    uidplus: true,
                },
                exists: 2,
            }
        );

        let mut s = login(&m).await;
        let unseen = s.select("INBOX").await.unwrap().unseen;
        let seen = s.search("SEEN").await.unwrap();
        s.logout().await.unwrap();
        assert!(
            seen.is_empty(),
            "probe set \\Seen: {seen:?} (unseen {unseen:?})"
        );
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn probe_reports_a_wrong_password_as_a_login_error() {
        let m = Mailbox {
            password: Secret::new("wrong"),
            ..mailbox()
        };
        let err = probe(&m, &PlainConnector, Duration::from_secs(10))
            .await
            .unwrap_err();
        assert!(matches!(err, WatchError::Login(_)), "{err:?}");
    }

    #[tokio::test]
    #[ignore = "needs network access to imap.gmail.com"]
    async fn tls_connector_verifies_a_public_server_with_the_bundled_roots() {
        let stream = TlsConnector::new()
            .unwrap()
            .connect("imap.gmail.com", 993)
            .await
            .unwrap();
        let mut client = Client::new(stream);
        let greeting = client.read_response().await.unwrap().unwrap();
        assert!(
            format!("{:?}", greeting.parsed()).contains("Gimap"),
            "{:?}",
            greeting.parsed()
        );
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn first_start_skips_old_mail_and_delivers_new_mail_without_marking_it_seen() {
        let m = mailbox();
        append(&m, "old").await;
        let state = Arc::new(MemoryStateStore::default());
        let (task, mut rx) = start(&m, state.clone());
        wait_until_watching(&state, &m.name).await;

        append(&m, "new").await;
        let got = next(&mut rx).await;
        assert_eq!(subject_of(&got), "new");
        assert_eq!(got.uid, 2);
        assert_eq!(state.load(&m.name).unwrap().last_uid, 2);
        assert!(rx.try_recv().is_err(), "old mail must not be delivered");

        let mut s = login(&m).await;
        s.select("INBOX").await.unwrap();
        let flags: Vec<_> = s
            .uid_fetch("2", "FLAGS")
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        let seen = flags[0].flags().any(|f| f == async_imap::types::Flag::Seen);
        assert!(!seen, "the watcher must not set \\Seen");
        task.abort();
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn resumes_after_the_saved_uid_in_order() {
        let m = mailbox();
        for s in ["one", "two", "three"] {
            append(&m, s).await;
        }
        let state = Arc::new(MemoryStateStore::default());
        state
            .save(
                &m.name,
                MailboxState {
                    uid_validity: uid_validity(&m).await,
                    last_uid: 1,
                },
            )
            .unwrap();
        let (task, mut rx) = start(&m, state.clone());
        assert_eq!(subject_of(&next(&mut rx).await), "two");
        assert_eq!(subject_of(&next(&mut rx).await), "three");
        task.abort();
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn changed_uidvalidity_starts_from_new_mail() {
        let m = mailbox();
        append(&m, "before").await;
        let state = Arc::new(MemoryStateStore::default());
        let v = uid_validity(&m).await;
        state
            .save(
                &m.name,
                MailboxState {
                    uid_validity: v.wrapping_add(1),
                    last_uid: 0,
                },
            )
            .unwrap();
        let (task, mut rx) = start(&m, state.clone());
        for _ in 0..100 {
            if state.load(&m.name).unwrap().uid_validity == v {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        append(&m, "after").await;
        assert_eq!(subject_of(&next(&mut rx).await), "after");
        task.abort();
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn many_messages_arriving_together_are_all_delivered() {
        let m = mailbox();
        let state = Arc::new(MemoryStateStore::default());
        let (task, mut rx) = start(&m, state.clone());
        wait_until_watching(&state, &m.name).await;
        for i in 0..5 {
            append(&m, &format!("burst {i}")).await;
        }
        for i in 0..5 {
            assert_eq!(subject_of(&next(&mut rx).await), format!("burst {i}"));
        }
        task.abort();
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn trash_moves_the_message_to_the_special_use_trash_folder() {
        let m = mailbox();
        let state = Arc::new(MemoryStateStore::default());
        let (task, mut rx) = start_with(&m, state.clone(), Some(DeleteAction::Trash));
        wait_until_watching(&state, &m.name).await;
        append(&m, "to trash").await;
        assert_eq!(subject_of(&next(&mut rx).await), "to trash");

        eventually("the message is in Trash", || async {
            subjects_in(&m, "Trash").await == ["to trash"]
        })
        .await;
        assert!(subjects_in(&m, "INBOX").await.is_empty());
        task.abort();
    }

    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn expunge_removes_only_that_message() {
        let m = mailbox();
        // Another client has marked an old message \\Deleted without expunging it.
        append(&m, "marked by someone else").await;
        let mut other = login(&m).await;
        other.select("INBOX").await.unwrap();
        let _: Vec<_> = other
            .uid_store("1", "+FLAGS.SILENT (\\Deleted)")
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        other.logout().await.unwrap();

        let state = Arc::new(MemoryStateStore::default());
        let (task, mut rx) = start_with(&m, state.clone(), Some(DeleteAction::Expunge));
        wait_until_watching(&state, &m.name).await;
        append(&m, "to expunge").await;
        assert_eq!(subject_of(&next(&mut rx).await), "to expunge");

        eventually("only the new message is expunged", || async {
            subjects_in(&m, "INBOX").await == ["marked by someone else"]
        })
        .await;
        assert!(subjects_in(&m, "Trash").await.is_empty());
        task.abort();
    }

    /// The whole path `noroshi run` wires up: watch -> rules -> notifier -> delete.
    #[tokio::test]
    #[ignore = "needs the IMAP test server (Dovecot)"]
    async fn dispatcher_notifies_then_trashes_and_keeps_mail_whose_notification_failed() {
        use crate::config::Config;
        use crate::dispatch::Dispatcher;
        use noroshi_core::{RetryPolicy, Sender};
        use wiremock::matchers::{body_partial_json, method};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let hook = MockServer::start().await;
        Mock::given(method("POST"))
            .and(body_partial_json(
                serde_json::json!({ "title": "Wordfence: broken hook" }),
            ))
            .respond_with(ResponseTemplate::new(400))
            .mount(&hook)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&hook)
            .await;
        let m = mailbox();
        let config = Config::from_toml_str(
            &format!(
                r#"
                [[notifier]]
                name = "hook"
                type = "webhook"
                url = "{}/hook"

                [[rule]]
                name = "wordfence"
                subject = "wordfence"
                notify = ["hook"]
                delete = "trash"
                "#,
                hook.uri()
            ),
            |_| None,
        )
        .unwrap();
        let dispatcher = Dispatcher::new(
            &config,
            Sender::new(RetryPolicy { delays: vec![] }).unwrap(),
        );

        let state = Arc::new(MemoryStateStore::default());
        let task = tokio::spawn({
            let (m, state) = (m.clone(), state.clone());
            async move {
                let status = MailboxStatus::new(&m);
                watch(
                    &m,
                    &PlainConnector,
                    &dispatcher,
                    state.as_ref(),
                    &status,
                    &opts(),
                )
                .await
            }
        });
        wait_until_watching(&state, &m.name).await;
        append(&m, "Wordfence: broken hook").await;
        append(&m, "Wordfence: alert").await;
        append(&m, "lunch").await;

        eventually("the alert is trashed", || async {
            subjects_in(&m, "Trash").await == ["Wordfence: alert"]
        })
        .await;
        assert_eq!(
            subjects_in(&m, "INBOX").await,
            ["Wordfence: broken hook", "lunch"]
        );
        let titles: Vec<String> = hook
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| {
                serde_json::from_slice::<serde_json::Value>(&r.body).unwrap()["title"].to_string()
            })
            .collect();
        assert_eq!(
            titles,
            ["\"Wordfence: broken hook\"", "\"Wordfence: alert\""]
        );
        task.abort();
    }

    /// A resender for `m` whose webhook notifier "hook" answers 200, and a
    /// history holding one notification of UID 1 that failed on "hook".
    async fn resend_setup(
        m: &Mailbox,
        uid_validity: u32,
    ) -> (
        crate::resend::Resender<PlainConnector>,
        Arc<crate::status::History>,
        wiremock::MockServer,
    ) {
        use crate::config::Config;
        use crate::dispatch::Dispatcher;
        use crate::status::{History, Notification, NotifierResult, Resend};
        use noroshi_core::{RetryPolicy, Sender};
        use wiremock::matchers::method;
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let hook = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&hook)
            .await;
        let config = Config::from_toml_str(
            &format!(
                "[[notifier]]\nname = \"hook\"\ntype = \"webhook\"\nurl = \"{}/hook\"\n",
                hook.uri()
            ),
            |_| None,
        )
        .unwrap();
        let dispatcher = Dispatcher::new(
            &config,
            Sender::new(RetryPolicy { delays: vec![] }).unwrap(),
        );
        let history = Arc::new(History::new(10));
        history.push(Notification {
            id: 0,
            at: std::time::SystemTime::now(),
            mailbox: m.name.clone(),
            uid_validity,
            uid: 1,
            from: "alert@example.com".into(),
            subject: "Wordfence: alert".into(),
            results: vec![NotifierResult {
                notifier: "hook".into(),
                rule: "wordfence".into(),
                error: Some("HTTP 500".into()),
            }],
            delete: Some(DeleteAction::Trash),
            resend: Resend::Never,
        });
        let resender = crate::resend::Resender::new(
            Arc::new(crate::live::Live::new(dispatcher, vec![m.clone()])),
            Arc::new(PlainConnector),
            history.clone(),
            Duration::from_secs(10),
        );
        (resender, history, hook)
    }

    fn resend_outcome(history: &crate::status::History) -> crate::status::Resend {
        history.recent()[0].resend.clone()
    }

    #[tokio::test]
    #[ignore]
    async fn resend_delivers_to_the_failed_notifier_then_deletes() {
        let m = mailbox();
        append(&m, "Wordfence: alert").await;
        let (resender, history, hook) = resend_setup(&m, uid_validity(&m).await).await;

        resender.resend(1).await.unwrap();

        let n = &history.recent()[0];
        assert!(n.delivered(), "{n:?}");
        assert!(
            matches!(
                resend_outcome(&history),
                crate::status::Resend::Done { error: None, .. }
            ),
            "{:?}",
            n.resend
        );
        let sent = hook.received_requests().await.unwrap();
        assert_eq!(sent.len(), 1);
        let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(body["title"], "Wordfence: alert");
        assert_eq!(body["rule"], "wordfence");
        assert_eq!(subjects_in(&m, "Trash").await, ["Wordfence: alert"]);
        assert!(subjects_in(&m, "INBOX").await.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn resend_reports_a_message_that_is_gone() {
        let m = mailbox();
        let (resender, history, hook) = resend_setup(&m, uid_validity(&m).await).await;

        resender.resend(1).await.unwrap();

        let crate::status::Resend::Done { error: Some(e), .. } = resend_outcome(&history) else {
            panic!("expected a failed resend: {:?}", resend_outcome(&history));
        };
        assert_eq!(e, "message UID 1 is no longer in the folder");
        assert!(hook.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn resend_refuses_a_uid_from_another_uidvalidity() {
        let m = mailbox();
        append(&m, "Wordfence: alert").await;
        let (resender, history, hook) = resend_setup(&m, uid_validity(&m).await + 1).await;

        resender.resend(1).await.unwrap();

        let crate::status::Resend::Done { error: Some(e), .. } = resend_outcome(&history) else {
            panic!("expected a failed resend: {:?}", resend_outcome(&history));
        };
        assert!(e.contains("UIDVALIDITY changed"), "{e}");
        assert!(hook.received_requests().await.unwrap().is_empty());
        assert_eq!(subjects_in(&m, "INBOX").await, ["Wordfence: alert"]);
    }
}
