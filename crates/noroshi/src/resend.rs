//! Resending a failed notification from the web UI: fetch the message again
//! by UID, send it to the notifiers that failed, and carry out the rule's
//! delete once every notifier has succeeded.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::DeleteAction;
use crate::dispatch::Dispatcher;
use crate::live::Live;
use crate::mail::ParsedMail;
use crate::status::{History, Notification, NotifierResult, ResendRefused};
use crate::watch::{Connector, Handler, Incoming, refetch};

/// Resends entries of a [`History`], with the current mailboxes and notifiers.
pub struct Resender<C> {
    live: Arc<Live>,
    connector: Arc<C>,
    history: Arc<History>,
    /// Timeout of each IMAP command.
    timeout: Duration,
}

impl<C: Connector> Resender<C> {
    pub fn new(
        live: Arc<Live>,
        connector: Arc<C>,
        history: Arc<History>,
        timeout: Duration,
    ) -> Resender<C> {
        Resender {
            live,
            connector,
            history,
            timeout,
        }
    }

    /// Resends notification `id` to the notifiers that failed, in an IMAP
    /// session of its own, and records the outcome in the history. Errors only
    /// when the resend was not started.
    pub async fn resend(&self, id: u64) -> Result<(), ResendRefused> {
        let n = self.begin(id)?;
        self.run(n).await;
        Ok(())
    }

    /// Marks notification `id` as being resent and returns it for [`run`](Self::run).
    pub fn begin(&self, id: u64) -> Result<Notification, ResendRefused> {
        self.history.begin_resend(id)
    }

    /// Carries out a resend started with [`begin`](Self::begin). Run it to the
    /// end (in a task of its own when a client may go away): if it is dropped
    /// halfway, the entry stays marked as running.
    pub async fn run(&self, n: Notification) {
        let current = self.live.current();
        let retry = Retry {
            dispatcher: &current.dispatcher,
            targets: n
                .results
                .iter()
                .filter(|r| r.error.is_some())
                .map(|r| (r.notifier.clone(), r.rule.clone()))
                .collect(),
            delete: n.delete,
            results: Mutex::new(Vec::new()),
        };
        let error = match current.mailboxes.iter().find(|m| m.name == n.mailbox) {
            None => Some(format!("mailbox \"{}\" is no longer configured", n.mailbox)),
            Some(m) => refetch(
                m,
                self.connector.as_ref(),
                &retry,
                n.uid_validity,
                n.uid,
                self.timeout,
            )
            .await
            .err()
            .map(|e| e.to_string()),
        };
        if let Some(e) = &error {
            tracing::error!(mailbox = %n.mailbox, uid = n.uid, error = %e, "resend failed");
        }
        let results = retry.results.into_inner().unwrap();
        self.history.finish_resend(n.id, results, error);
    }
}

/// The [`Handler`] for one resend: sends to `targets` only.
struct Retry<'a> {
    dispatcher: &'a Dispatcher,
    /// `(notifier, rule)` pairs that failed before.
    targets: Vec<(String, String)>,
    delete: Option<DeleteAction>,
    results: Mutex<Vec<NotifierResult>>,
}

impl Handler for Retry<'_> {
    /// Returns the delete action when every target succeeded: the other
    /// notifiers had already.
    async fn handle(&self, message: Incoming) -> Option<DeleteAction> {
        let mail = ParsedMail::parse(&message.raw);
        let deliveries = self
            .dispatcher
            .deliver(&mail, Some(&message.mailbox), self.targets.clone())
            .await;
        let (mailbox, uid) = (message.mailbox.as_str(), message.uid);
        for d in &deliveries {
            match &d.result {
                Ok(()) => {
                    tracing::info!(mailbox, uid, rule = %d.rule, notifier = %d.notifier, subject = %mail.subject, "resent")
                }
                Err(e) => {
                    tracing::error!(mailbox, uid, rule = %d.rule, notifier = %d.notifier, subject = %mail.subject, error = %e, "resend failed")
                }
            }
        }
        let all_sent = deliveries.iter().all(|d| d.result.is_ok());
        *self.results.lock().unwrap() = deliveries.iter().map(NotifierResult::from).collect();
        self.delete.filter(|_| all_sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Mailbox};
    use crate::status::Resend;
    use crate::watch::TlsConnector;
    use noroshi_core::{RetryPolicy, Secret, Sender};
    use std::time::SystemTime;

    fn mailbox(name: &str, port: u16) -> Mailbox {
        Mailbox {
            name: name.into(),
            host: "127.0.0.1".into(),
            port,
            username: "u".into(),
            password: Secret::new("pw"),
            folder: "INBOX".into(),
            poll_interval: Duration::from_secs(60),
        }
    }

    fn resender(mailboxes: Vec<Mailbox>, history: Arc<History>) -> Resender<TlsConnector> {
        let config = Config::from_toml_str(
            r#"
            [[notifier]]
            name = "a"
            type = "webhook"
            url = "http://127.0.0.1:9/a"
            "#,
            |_| None,
        )
        .unwrap();
        let sender = Sender::new(RetryPolicy { delays: vec![] }).unwrap();
        Resender::new(
            Arc::new(Live::new(Dispatcher::new(&config, sender), mailboxes)),
            Arc::new(TlsConnector::new().unwrap()),
            history,
            Duration::from_secs(5),
        )
    }

    fn failed(mailbox: &str) -> Notification {
        Notification {
            id: 0,
            at: SystemTime::now(),
            mailbox: mailbox.into(),
            uid_validity: 1,
            uid: 5,
            from: String::new(),
            subject: "alert".into(),
            results: vec![NotifierResult {
                notifier: "a".into(),
                rule: "r".into(),
                error: Some("HTTP 500".into()),
            }],
            delete: None,
            resend: Resend::Never,
        }
    }

    fn resend_error(history: &History) -> String {
        match &history.recent()[0].resend {
            Resend::Done { error: Some(e), .. } => e.clone(),
            other => panic!("expected a failed resend, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_mailbox_no_longer_configured_is_reported() {
        let history = Arc::new(History::new(10));
        history.push(failed("gone"));
        let r = resender(vec![mailbox("alerts", 9)], history.clone());

        r.resend(1).await.unwrap();

        assert_eq!(
            resend_error(&history),
            "mailbox \"gone\" is no longer configured"
        );
        assert_eq!(
            history.recent()[0].results[0].error.as_deref(),
            Some("HTTP 500")
        );
    }

    #[tokio::test]
    async fn a_mailbox_that_cannot_be_reached_is_reported() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let history = Arc::new(History::new(10));
        history.push(failed("alerts"));
        let r = resender(vec![mailbox("alerts", port)], history.clone());

        r.resend(1).await.unwrap();

        assert!(
            resend_error(&history).starts_with("cannot connect:"),
            "{}",
            resend_error(&history)
        );
    }

    #[tokio::test]
    async fn unknown_or_delivered_entries_are_refused() {
        let history = Arc::new(History::new(10));
        let mut delivered = failed("alerts");
        delivered.results[0].error = None;
        history.push(delivered);
        let r = resender(vec![mailbox("alerts", 9)], history.clone());

        assert_eq!(r.resend(1).await, Err(ResendRefused::Delivered));
        assert_eq!(r.resend(2).await, Err(ResendRefused::NotFound));
    }
}
