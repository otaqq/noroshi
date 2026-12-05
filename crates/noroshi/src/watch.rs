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

use async_imap::types::UnsolicitedResponse;
use async_imap::{Client, Session};
use futures_util::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use crate::config::{DeleteAction, Mailbox};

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
    /// Poll interval for servers without IDLE.
    pub poll_interval: Duration,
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
            poll_interval: Duration::from_secs(60),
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
        let config = crate::tls::client_config()?;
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
    #[error("{0}: {1}")]
    Imap(&'static str, async_imap::error::Error),
    #[error("{0} timed out")]
    Timeout(&'static str),
    #[error("the server reported no UIDVALIDITY for the folder")]
    NoUidValidity,
    #[error("cannot save the state: {0}")]
    State(io::Error),
}

/// Watches `mailbox` forever: reconnects with backoff whenever a session ends.
/// Stop it by dropping or aborting the future.
pub async fn watch<C: Connector, H: Handler, S: StateStore>(
    mailbox: &Mailbox,
    connector: &C,
    handler: &H,
    state: &S,
    opts: &WatchOptions,
) {
    let mut backoff = opts.backoff_min;
    loop {
        let mut selected = false;
        let err = match session(mailbox, connector, handler, state, opts, &mut selected).await {
            Ok(never) => match never {},
            Err(e) => e,
        };
        if selected {
            backoff = opts.backoff_min;
        }
        tracing::warn!(mailbox = %mailbox.name, error = %err, retry_in = ?backoff, "IMAP session ended");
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

/// One connection: connect, log in, select, then fetch and IDLE until an error.
async fn session<C: Connector, H: Handler, S: StateStore>(
    mailbox: &Mailbox,
    connector: &C,
    handler: &H,
    state: &S,
    opts: &WatchOptions,
    selected: &mut bool,
) -> Result<Infallible, WatchError> {
    let t = opts.command_timeout;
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
    let mut session = tokio::time::timeout(
        t,
        client.login(&mailbox.username, mailbox.password.expose()),
    )
    .await
    .map_err(|_| WatchError::Timeout("login"))?
    .map_err(|(e, _)| WatchError::Login(e.to_string()))?;

    let has_idle = command("CAPABILITY", t, session.capabilities())
        .await?
        .has_str("IDLE");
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

    loop {
        // Anything queued so far is covered by the fetch below.
        while session.unsolicited_responses.try_recv().is_ok() {}
        fetch_new(&mut session, mailbox, handler, state, &mut progress, t).await?;

        if !has_idle {
            tokio::time::sleep(opts.poll_interval).await;
            command("NOOP", t, session.noop()).await?;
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
    }
}

/// Hands every message newer than `progress.last_uid` to the handler, oldest first,
/// saving progress after each one.
async fn fetch_new<T, H: Handler, S: StateStore>(
    session: &mut Session<T>,
    mailbox: &Mailbox,
    handler: &H,
    state: &S,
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
        let items = format!("(UID BODY.PEEK[]<0.{MAX_FETCH_BYTES}>)");
        let fetched: Vec<_> = command("UID FETCH", t, async {
            session
                .uid_fetch(uid.to_string(), &items)
                .await?
                .try_collect()
                .await
        })
        .await?;
        let raw = fetched
            .iter()
            .find(|f| f.uid == Some(uid))
            .and_then(|f| f.body())
            .map(<[u8]>::to_vec);

        match raw {
            Some(raw) => {
                let message = Incoming {
                    mailbox: mailbox.name.clone(),
                    uid_validity: progress.uid_validity,
                    uid,
                    raw,
                };
                if let Some(action) = handler.handle(message).await {
                    tracing::warn!(mailbox = %mailbox.name, uid, ?action, "delete is not implemented yet");
                }
            }
            // Expunged by someone else in the meantime.
            None => tracing::debug!(mailbox = %mailbox.name, uid, "message vanished before fetch"),
        }
        progress.last_uid = uid;
        state
            .save(&mailbox.name, *progress)
            .map_err(WatchError::State)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! These tests need an IMAP server without TLS and with any-login accounts,
    //! e.g. GreenMail: see "IMAP tests" in the development docs.
    //! Run with `cargo test -- --ignored`.

    use super::*;
    use crate::config::Secret;
    use std::sync::atomic::{AtomicU32, Ordering};
    use tokio::sync::mpsc;

    struct PlainConnector;

    impl Connector for PlainConnector {
        type Stream = TcpStream;
        async fn connect(&self, host: &str, port: u16) -> io::Result<TcpStream> {
            TcpStream::connect((host, port)).await
        }
    }

    struct Collect(mpsc::UnboundedSender<Incoming>);

    impl Handler for Collect {
        async fn handle(&self, message: Incoming) -> Option<DeleteAction> {
            self.0.send(message).unwrap();
            None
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

    fn start(
        m: &Mailbox,
        state: Arc<MemoryStateStore>,
    ) -> (
        tokio::task::JoinHandle<()>,
        mpsc::UnboundedReceiver<Incoming>,
    ) {
        let (tx, rx) = mpsc::unbounded_channel();
        let m = m.clone();
        let task = tokio::spawn(async move {
            watch(&m, &PlainConnector, &Collect(tx), state.as_ref(), &opts()).await;
        });
        (task, rx)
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

    fn subject_of(m: &Incoming) -> String {
        let text = String::from_utf8_lossy(&m.raw);
        text.lines()
            .find_map(|l| l.strip_prefix("Subject: "))
            .unwrap_or_default()
            .to_string()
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
    #[ignore = "needs an IMAP test server (GreenMail)"]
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
    #[ignore = "needs an IMAP test server (GreenMail)"]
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
    #[ignore = "needs an IMAP test server (GreenMail)"]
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
    #[ignore = "needs an IMAP test server (GreenMail)"]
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
}
