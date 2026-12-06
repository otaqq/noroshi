//! What the watcher is doing, for the web UI: one entry per mailbox, written
//! by the watch loop and read by the status page.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::config::Mailbox;

/// The state of every configured mailbox, in configuration order.
#[derive(Debug)]
pub struct Status {
    started: SystemTime,
    mailboxes: Vec<Arc<MailboxStatus>>,
}

impl Status {
    pub fn new(mailboxes: &[Mailbox]) -> Status {
        Status {
            started: SystemTime::now(),
            mailboxes: mailboxes
                .iter()
                .map(|m| Arc::new(MailboxStatus::new(m)))
                .collect(),
        }
    }

    /// When the watcher started.
    pub fn started(&self) -> SystemTime {
        self.started
    }

    pub fn mailboxes(&self) -> &[Arc<MailboxStatus>] {
        &self.mailboxes
    }
}

/// One mailbox: fixed facts from the configuration and the latest [`MailboxView`].
#[derive(Debug)]
pub struct MailboxStatus {
    pub name: String,
    /// `username@host`; the port is added when it is not 993.
    pub account: String,
    pub folder: String,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Secret;

    fn mailbox(name: &str, port: u16) -> Mailbox {
        Mailbox {
            name: name.into(),
            host: "imap.example.com".into(),
            port,
            username: "alerts@example.com".into(),
            password: Secret::new("pw"),
            folder: "INBOX".into(),
        }
    }

    #[test]
    fn status_lists_mailboxes_in_configuration_order() {
        let status = Status::new(&[mailbox("b", 993), mailbox("a", 993)]);
        let names: Vec<&str> = status.mailboxes().iter().map(|m| m.name.as_str()).collect();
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
}
