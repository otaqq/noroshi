//! What the watcher is doing, for the web UI: one entry per mailbox, written
//! by the watch loop, and the recent notifications, written by the
//! dispatcher. Read by the status page.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use crate::config::{DeleteAction, Mailbox};

/// The state of every configured mailbox, in configuration order, and the
/// recent notifications.
#[derive(Debug)]
pub struct Status {
    started: SystemTime,
    mailboxes: RwLock<Vec<Arc<MailboxStatus>>>,
    history: Arc<History>,
    config: Mutex<ConfigView>,
}

/// The configuration in use, and what is wrong with a newer one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigView {
    /// When the configuration in use was read.
    pub loaded: SystemTime,
    /// When the file was read last and refused, and why.
    pub refused: Option<(SystemTime, String)>,
}

impl Status {
    /// Keeps up to `history` recent notifications (none with 0).
    pub fn new(mailboxes: &[Mailbox], history: usize) -> Status {
        Status {
            started: SystemTime::now(),
            mailboxes: RwLock::new(
                mailboxes
                    .iter()
                    .map(|m| Arc::new(MailboxStatus::new(m)))
                    .collect(),
            ),
            history: Arc::new(History::new(history)),
            config: Mutex::new(ConfigView {
                loaded: SystemTime::now(),
                refused: None,
            }),
        }
    }

    pub fn history(&self) -> &Arc<History> {
        &self.history
    }

    pub fn config(&self) -> ConfigView {
        self.config.lock().unwrap().clone()
    }

    /// A configuration was read and is in use from now on.
    pub fn config_loaded(&self) {
        *self.config.lock().unwrap() = ConfigView {
            loaded: SystemTime::now(),
            refused: None,
        };
    }

    /// A configuration was read but not used; `error` is shown on the page,
    /// so it must not hold a secret.
    pub fn config_refused(&self, error: String) {
        self.config.lock().unwrap().refused = Some((SystemTime::now(), error));
    }

    /// When the watcher started.
    pub fn started(&self) -> SystemTime {
        self.started
    }

    pub fn mailboxes(&self) -> Vec<Arc<MailboxStatus>> {
        self.mailboxes.read().unwrap().clone()
    }

    /// Replaces the list after a reload.
    pub fn set_mailboxes(&self, mailboxes: Vec<Arc<MailboxStatus>>) {
        *self.mailboxes.write().unwrap() = mailboxes;
    }
}

/// One mailbox: fixed facts from the configuration and the latest [`MailboxView`].
#[derive(Debug)]
pub struct MailboxStatus {
    pub name: String,
    /// `username@host`; the port is added when it is not 993.
    pub account: String,
    pub folder: String,
    /// Used when the server has no IDLE.
    pub poll_interval: Duration,
    view: Mutex<MailboxView>,
}

/// A snapshot of one mailbox's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxView {
    pub connection: Connection,
    /// When `connection` last changed.
    pub since: SystemTime,
    /// Whether the server supports IDLE (else the folder is polled); known once logged in.
    pub idle: Option<bool>,
    /// The last time the server answered while the folder was watched: the end of
    /// an IDLE, a poll, or the folder being opened.
    pub last_response: Option<SystemTime>,
    /// The highest UID handled, as kept in the state file.
    pub last_uid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    /// Logging in and opening the folder.
    Connecting,
    /// The folder is open and watched.
    Watching,
    /// The session ended with `error`; the next attempt is at `retry_at`.
    Retrying { error: String, retry_at: SystemTime },
}

impl MailboxStatus {
    pub fn new(m: &Mailbox) -> MailboxStatus {
        let account = if m.port == 993 {
            format!("{}@{}", m.username, m.host)
        } else {
            format!("{}@{}:{}", m.username, m.host, m.port)
        };
        MailboxStatus {
            name: m.name.clone(),
            account,
            folder: m.folder.clone(),
            poll_interval: m.poll_interval,
            view: Mutex::new(MailboxView {
                connection: Connection::Connecting,
                since: SystemTime::now(),
                idle: None,
                last_response: None,
                last_uid: None,
            }),
        }
    }

    pub fn view(&self) -> MailboxView {
        self.view.lock().unwrap().clone()
    }

    fn update(&self, f: impl FnOnce(&mut MailboxView)) {
        f(&mut self.view.lock().unwrap());
    }

    fn set_connection(&self, connection: Connection) {
        self.update(|v| {
            v.connection = connection;
            v.since = SystemTime::now();
        });
    }

    /// A new session starts.
    pub fn connecting(&self) {
        self.set_connection(Connection::Connecting);
    }

    /// The folder is open: watched with IDLE or by polling, from `last_uid` on.
    pub fn watching(&self, idle: bool, last_uid: u32) {
        let now = SystemTime::now();
        self.update(|v| {
            v.connection = Connection::Watching;
            v.since = now;
            v.idle = Some(idle);
            v.last_response = Some(now);
            v.last_uid = Some(last_uid);
        });
    }

    /// The server answered (an IDLE ended, a poll succeeded).
    pub fn responded(&self) {
        self.update(|v| v.last_response = Some(SystemTime::now()));
    }

    /// Message `uid` was handled and saved.
    pub fn handled(&self, uid: u32) {
        self.update(|v| v.last_uid = Some(uid));
    }

    /// The session ended with `error`; the next attempt is in `retry_in`.
    pub fn ended(&self, error: String, retry_in: Duration) {
        let now = SystemTime::now();
        self.update(|v| {
            v.connection = Connection::Retrying {
                error,
                retry_at: now + retry_in,
            };
            v.since = now;
        });
    }
}

/// One mail that was sent to notifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Assigned by [`History::push`]; identifies the entry for a resend.
    pub id: u64,
    pub at: SystemTime,
    pub mailbox: String,
    pub uid_validity: u32,
    pub uid: u32,
    pub from: String,
    pub subject: String,
    /// One per notifier, in the order they were chosen.
    pub results: Vec<NotifierResult>,
    /// The rules' delete action, carried out once every notifier has succeeded.
    pub delete: Option<DeleteAction>,
    pub resend: Resend,
}

/// Whether a notification was resent from the web UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Resend {
    #[default]
    Never,
    Running,
    /// The last resend finished at `at`; `error` when the message could not
    /// be fetched again (the notifiers' own results are in `results`).
    Done {
        at: SystemTime,
        error: Option<String>,
    },
}

/// Why [`History::begin_resend`] refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ResendRefused {
    #[error("the notification is no longer in the history")]
    NotFound,
    #[error("a resend is already running")]
    Running,
    #[error("every notifier already succeeded")]
    Delivered,
}

impl Notification {
    /// True when every notifier succeeded.
    pub fn delivered(&self) -> bool {
        self.results.iter().all(|r| r.error.is_none())
    }
}

/// The result of one notifier for a [`Notification`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifierResult {
    pub notifier: String,
    /// The rule that chose this notifier.
    pub rule: String,
    /// `None` when sent.
    pub error: Option<String>,
}

/// The most recent notifications, in memory: lost on restart.
#[derive(Debug)]
pub struct History {
    capacity: usize,
    entries: Mutex<Entries>,
}

#[derive(Debug, Default)]
struct Entries {
    next_id: u64,
    /// Newest first.
    list: VecDeque<Notification>,
}

impl History {
    pub fn new(capacity: usize) -> History {
        History {
            capacity,
            entries: Mutex::new(Entries::default()),
        }
    }

    /// How many notifications are kept at most.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Adds `n` with the next id, dropping the oldest entry when full.
    pub fn push(&self, mut n: Notification) {
        if self.capacity == 0 {
            return;
        }
        let mut entries = self.entries.lock().unwrap();
        entries.next_id += 1;
        n.id = entries.next_id;
        if entries.list.len() == self.capacity {
            entries.list.pop_back();
        }
        entries.list.push_front(n);
    }

    /// The kept notifications, newest first.
    pub fn recent(&self) -> Vec<Notification> {
        self.entries.lock().unwrap().list.iter().cloned().collect()
    }

    /// Marks notification `id` as being resent and returns it, unless it is
    /// gone, already being resent, or fully delivered.
    pub fn begin_resend(&self, id: u64) -> Result<Notification, ResendRefused> {
        let mut entries = self.entries.lock().unwrap();
        let n = entries
            .list
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or(ResendRefused::NotFound)?;
        if n.resend == Resend::Running {
            return Err(ResendRefused::Running);
        }
        if n.delivered() {
            return Err(ResendRefused::Delivered);
        }
        n.resend = Resend::Running;
        Ok(n.clone())
    }

    /// Ends the resend of `id`: replaces the result of every notifier in
    /// `results`, and records `error` if the message could not be fetched.
    /// Nothing happens if the entry has dropped out of the history meanwhile.
    pub fn finish_resend(&self, id: u64, results: Vec<NotifierResult>, error: Option<String>) {
        let mut entries = self.entries.lock().unwrap();
        let Some(n) = entries.list.iter_mut().find(|n| n.id == id) else {
            return;
        };
        for new in results {
            if let Some(old) = n.results.iter_mut().find(|r| r.notifier == new.notifier) {
                *old = new;
            }
        }
        n.resend = Resend::Done {
            at: SystemTime::now(),
            error,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noroshi_core::Secret;

    fn mailbox(name: &str, port: u16) -> Mailbox {
        Mailbox {
            name: name.into(),
            host: "imap.example.com".into(),
            port,
            username: "alerts@example.com".into(),
            password: Secret::new("pw"),
            folder: "INBOX".into(),
            poll_interval: Duration::from_secs(60),
        }
    }

    #[test]
    fn status_lists_mailboxes_in_configuration_order() {
        let status = Status::new(&[mailbox("b", 993), mailbox("a", 993)], 10);
        let names: Vec<String> = status.mailboxes().iter().map(|m| m.name.clone()).collect();
        assert_eq!(names, ["b", "a"]);
    }

    #[test]
    fn account_shows_the_port_only_when_it_is_not_993() {
        assert_eq!(
            MailboxStatus::new(&mailbox("m", 993)).account,
            "alerts@example.com@imap.example.com"
        );
        assert_eq!(
            MailboxStatus::new(&mailbox("m", 3143)).account,
            "alerts@example.com@imap.example.com:3143"
        );
    }

    #[test]
    fn a_new_mailbox_is_connecting_with_nothing_known() {
        let v = MailboxStatus::new(&mailbox("m", 993)).view();
        assert_eq!(v.connection, Connection::Connecting);
        assert_eq!((v.idle, v.last_response, v.last_uid), (None, None, None));
    }

    #[test]
    fn the_view_follows_a_session() {
        let m = MailboxStatus::new(&mailbox("m", 993));
        let before = SystemTime::now();

        m.watching(true, 41);
        let v = m.view();
        assert_eq!(v.connection, Connection::Watching);
        assert_eq!((v.idle, v.last_uid), (Some(true), Some(41)));
        assert!(v.since >= before);
        assert!(v.last_response.unwrap() >= before);

        m.handled(42);
        m.responded();
        assert_eq!(m.view().last_uid, Some(42));

        m.ended("IDLE timed out".into(), Duration::from_secs(60));
        let v = m.view();
        let Connection::Retrying { error, retry_at } = &v.connection else {
            panic!("expected Retrying, got {:?}", v.connection);
        };
        assert_eq!(error, "IDLE timed out");
        assert_eq!(
            retry_at.duration_since(v.since).unwrap(),
            Duration::from_secs(60)
        );
        // What was learned in the session is kept while retrying
        assert_eq!((v.idle, v.last_uid), (Some(true), Some(42)));

        m.connecting();
        assert_eq!(m.view().connection, Connection::Connecting);
    }

    fn notification(uid: u32, errors: &[Option<&str>]) -> Notification {
        Notification {
            id: 0,
            at: SystemTime::now(),
            mailbox: "m".into(),
            uid_validity: 1,
            uid,
            from: "wordpress@example.com".into(),
            subject: format!("alert {uid}"),
            results: errors
                .iter()
                .enumerate()
                .map(|(i, e)| NotifierResult {
                    notifier: format!("n{i}"),
                    rule: "r".into(),
                    error: e.map(String::from),
                })
                .collect(),
            delete: None,
            resend: Resend::Never,
        }
    }

    #[test]
    fn history_keeps_the_newest_entries_first_up_to_its_capacity() {
        let h = History::new(2);
        for uid in 1..=3 {
            h.push(notification(uid, &[None]));
        }
        let uids: Vec<u32> = h.recent().iter().map(|n| n.uid).collect();
        assert_eq!(uids, [3, 2]);
        assert_eq!(h.capacity(), 2);
    }

    #[test]
    fn history_with_no_capacity_keeps_nothing() {
        let h = History::new(0);
        h.push(notification(1, &[None]));
        assert!(h.recent().is_empty());
    }

    #[test]
    fn a_notification_is_delivered_only_when_every_notifier_succeeded() {
        assert!(notification(1, &[None, None]).delivered());
        assert!(!notification(1, &[None, Some("HTTP 500")]).delivered());
    }

    #[test]
    fn push_numbers_the_entries() {
        let h = History::new(10);
        h.push(notification(1, &[None]));
        h.push(notification(2, &[None]));
        let ids: Vec<u64> = h.recent().iter().map(|n| n.id).collect();
        assert_eq!(ids, [2, 1]);
    }

    #[test]
    fn a_resend_replaces_the_results_of_the_resent_notifiers() {
        let h = History::new(10);
        h.push(notification(1, &[None, Some("HTTP 500")]));

        let n = h.begin_resend(1).unwrap();
        assert_eq!(n.uid, 1);
        assert_eq!(h.recent()[0].resend, Resend::Running);
        assert_eq!(h.begin_resend(1), Err(ResendRefused::Running));

        h.finish_resend(
            1,
            vec![NotifierResult {
                notifier: "n1".into(),
                rule: "r".into(),
                error: None,
            }],
            None,
        );
        let n = &h.recent()[0];
        assert!(n.delivered());
        assert!(matches!(n.resend, Resend::Done { error: None, .. }));
        assert_eq!(h.begin_resend(1), Err(ResendRefused::Delivered));
    }

    #[test]
    fn a_failed_resend_keeps_the_results_and_records_the_error() {
        let h = History::new(10);
        h.push(notification(1, &[Some("HTTP 500")]));
        h.begin_resend(1).unwrap();
        h.finish_resend(
            1,
            vec![],
            Some("message UID 1 is no longer in the folder".into()),
        );
        let n = &h.recent()[0];
        assert!(!n.delivered());
        assert!(
            matches!(&n.resend, Resend::Done { error: Some(e), .. } if e.contains("no longer")),
            "{:?}",
            n.resend
        );
        // It can be tried again
        assert!(h.begin_resend(1).is_ok());
    }

    #[test]
    fn a_resend_of_an_unknown_entry_is_refused_and_finishing_it_is_harmless() {
        let h = History::new(1);
        h.push(notification(1, &[Some("HTTP 500")]));
        h.push(notification(2, &[Some("HTTP 500")]));
        assert_eq!(h.begin_resend(1), Err(ResendRefused::NotFound));
        h.finish_resend(1, vec![], None);
        assert_eq!(h.recent()[0].resend, Resend::Never);
    }
}
