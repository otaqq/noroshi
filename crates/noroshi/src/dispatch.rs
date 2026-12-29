//! From a decoded mail to delivered notifications: evaluate the rules, send to
//! every chosen notifier, and decide whether the rule's delete may run.
//!
//! Used by the watcher (as its [`Handler`]) and by `noroshi send`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use futures_util::future::join_all;

use crate::config::{Config, DeleteAction, Notifier, Rule};
use crate::mail::ParsedMail;
use crate::rules::{Decision, evaluate};
use crate::status::{History, Notification, NotifierResult, Resend};
use crate::watch::{Handler, Incoming};
use noroshi_core::{SendError, Sender};

/// Routes mail to notifiers according to the rules. Cheap to share behind an `Arc`.
#[derive(Debug)]
pub struct Dispatcher {
    rules: Vec<Rule>,
    notifiers: HashMap<String, Notifier>,
    sender: Sender,
    history: Option<Arc<History>>,
}

/// The result of delivering one notification.
#[derive(Debug)]
pub struct Delivery {
    pub notifier: String,
    /// The rule that sent the mail to this notifier; empty for direct sends.
    pub rule: String,
    pub result: Result<(), SendError>,
}

/// What happened to one mail.
#[derive(Debug)]
pub struct Outcome {
    pub decision: Decision,
    pub deliveries: Vec<Delivery>,
}

impl Outcome {
    /// True when every notifier succeeded (also when there were none).
    pub fn all_delivered(&self) -> bool {
        self.deliveries.iter().all(|d| d.result.is_ok())
    }

    /// The delete action to carry out: the rules' action, but only when every
    /// notifier succeeded, so a failed alert stays in the mailbox.
    pub fn delete(&self) -> Option<DeleteAction> {
        self.decision.delete.filter(|_| self.all_delivered())
    }
}

impl Dispatcher {
    /// Takes the rules and notifiers of a validated config.
    pub fn new(config: &Config, sender: Sender) -> Dispatcher {
        Dispatcher {
            rules: config.rules.clone(),
            notifiers: config
                .notifiers
                .iter()
                .map(|n| (n.name.clone(), n.clone()))
                .collect(),
            sender,
            history: None,
        }
    }

    /// Records every mail handled as a [`Handler`] that was sent to at least
    /// one notifier in `history`.
    pub fn with_history(mut self, history: Arc<History>) -> Dispatcher {
        self.history = Some(history);
        self
    }

    /// The configured notifier called `name`.
    pub fn notifier(&self, name: &str) -> Option<&Notifier> {
        self.notifiers.get(name)
    }

    /// Evaluates the rules for `mail` and delivers to every chosen notifier at
    /// once, each with the name of the first matching rule that listed it.
    pub async fn dispatch(&self, mail: &ParsedMail, mailbox: Option<&str>) -> Outcome {
        let decision = evaluate(&self.rules, &mail.meta(mailbox));
        let targets: Vec<(String, String)> = decision
            .notify
            .iter()
            .map(|n| (n.clone(), self.rule_for(&decision, n)))
            .collect();
        let deliveries = self.deliver(mail, mailbox, targets).await;
        Outcome {
            decision,
            deliveries,
        }
    }

    /// Delivers `mail` to the named notifiers without evaluating any rule.
    /// Unknown names fail with [`SendError::Client`].
    pub async fn send_to(&self, mail: &ParsedMail, notifiers: &[String]) -> Vec<Delivery> {
        let targets = notifiers
            .iter()
            .map(|n| (n.clone(), String::new()))
            .collect();
        self.deliver(mail, None, targets).await
    }

    /// The first matching rule that lists `notifier`.
    fn rule_for(&self, decision: &Decision, notifier: &str) -> String {
        decision
            .rules
            .iter()
            .find(|name| {
                self.rules
                    .iter()
                    .any(|r| &r.name == *name && r.notify.iter().any(|n| n == notifier))
            })
            .cloned()
            .unwrap_or_default()
    }

    /// Sends to `(notifier, rule)` pairs concurrently, so one slow or retrying
    /// notifier does not hold up the others. Unknown notifiers fail with
    /// [`SendError::Client`].
    pub async fn deliver(
        &self,
        mail: &ParsedMail,
        mailbox: Option<&str>,
        targets: Vec<(String, String)>,
    ) -> Vec<Delivery> {
        join_all(targets.into_iter().map(|(notifier, rule)| async move {
            let result = match self.notifiers.get(&notifier) {
                Some(n) => {
                    self.sender
                        .send(&n.target, &mail.notification(&rule, mailbox))
                        .await
                }
                None => Err(SendError::Client(format!(
                    "unknown notifier \"{notifier}\""
                ))),
            };
            Delivery {
                notifier,
                rule,
                result,
            }
        }))
        .await
    }
}

impl From<&Delivery> for NotifierResult {
    fn from(d: &Delivery) -> NotifierResult {
        NotifierResult {
            notifier: d.notifier.clone(),
            rule: d.rule.clone(),
            error: d.result.as_ref().err().map(ToString::to_string),
        }
    }
}

impl Handler for Dispatcher {
    /// Decodes the message, delivers it and logs the outcome. Returns the
    /// rule's delete action only when every notifier succeeded.
    async fn handle(&self, message: Incoming) -> Option<DeleteAction> {
        let mail = ParsedMail::parse(&message.raw);
        let outcome = self.dispatch(&mail, Some(&message.mailbox)).await;
        let mailbox = message.mailbox.as_str();
        let uid = message.uid;
        if outcome.decision.rules.is_empty() {
            tracing::debug!(mailbox, uid, subject = %mail.subject, "no rule matched");
        }
        for d in &outcome.deliveries {
            match &d.result {
                Ok(()) => {
                    tracing::info!(mailbox, uid, rule = %d.rule, notifier = %d.notifier, subject = %mail.subject, "notified")
                }
                Err(e) => {
                    tracing::error!(mailbox, uid, rule = %d.rule, notifier = %d.notifier, subject = %mail.subject, error = %e, "notification failed")
                }
            }
        }
        if outcome.decision.delete.is_some() && !outcome.all_delivered() {
            tracing::warn!(mailbox, uid, "not deleting: a notification failed");
        }
        if let Some(history) = &self.history
            && !outcome.deliveries.is_empty()
        {
            history.push(Notification {
                id: 0,
                at: SystemTime::now(),
                mailbox: message.mailbox.clone(),
                uid_validity: message.uid_validity,
                uid,
                from: mail.from.clone(),
                subject: mail.subject.clone(),
                results: outcome
                    .deliveries
                    .iter()
                    .map(NotifierResult::from)
                    .collect(),
                delete: outcome.decision.delete,
                resend: Resend::Never,
            });
        }
        outcome.delete()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noroshi_core::RetryPolicy;
    use serde_json::Value;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// A config with webhook notifiers `a` (→ /a) and `b` (→ /b) on `server`, plus `rules`.
    fn dispatcher(server: &MockServer, rules: &str) -> Dispatcher {
        let text = format!(
            r#"
            [[notifier]]
            name = "a"
            type = "webhook"
            url = "{uri}/a"

            [[notifier]]
            name = "b"
            type = "webhook"
            url = "{uri}/b"

            {rules}
            "#,
            uri = server.uri()
        );
        let config = Config::from_toml_str(&text, |_| None).unwrap();
        let sender = Sender::new(RetryPolicy { delays: vec![] }).unwrap();
        Dispatcher::new(&config, sender)
    }

    fn incoming(subject: &str) -> Incoming {
        Incoming {
            mailbox: "alerts".into(),
            uid_validity: 1,
            uid: 7,
            raw: format!(
                "From: wordpress@example.com\r\nTo: ops@example.com\r\nSubject: {subject}\r\n\r\nbody\r\n"
            )
            .into_bytes(),
        }
    }

    async fn ok(server: &MockServer, route: &str) {
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200))
            .mount(server)
            .await;
    }

    async fn bodies(server: &MockServer, route: &str) -> Vec<Value> {
        server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r.url.path() == route)
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }

    const TWO_RULES: &str = r#"
        [[rule]]
        name = "wordfence"
        subject = "wordfence"
        notify = ["a"]
        continue = true
        delete = "trash"

        [[rule]]
        name = "all-wordpress"
        from = "wordpress@"
        notify = ["a", "b"]
    "#;

    #[tokio::test]
    async fn delivers_to_every_notifier_with_the_rule_that_chose_it() {
        let server = MockServer::start().await;
        ok(&server, "/a").await;
        ok(&server, "/b").await;
        let d = dispatcher(&server, TWO_RULES);

        let action = d.handle(incoming("Wordfence alert")).await;

        assert_eq!(action, Some(DeleteAction::Trash));
        let a = bodies(&server, "/a").await;
        let b = bodies(&server, "/b").await;
        assert_eq!(a.len(), 1, "a is notified once although two rules list it");
        assert_eq!(a[0]["rule"], "wordfence");
        assert_eq!(a[0]["mailbox"], "alerts");
        assert_eq!(a[0]["title"], "Wordfence alert");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0]["rule"], "all-wordpress");
    }

    #[tokio::test]
    async fn a_failed_notifier_keeps_the_mail_but_the_others_are_still_notified() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/a"))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        ok(&server, "/b").await;
        let d = dispatcher(&server, TWO_RULES);

        let action = d.handle(incoming("Wordfence alert")).await;

        assert_eq!(action, None);
        assert_eq!(bodies(&server, "/b").await.len(), 1);
    }

    #[tokio::test]
    async fn a_rule_without_notifiers_deletes_right_away() {
        let server = MockServer::start().await;
        let d = dispatcher(
            &server,
            r#"
            [[rule]]
            name = "newsletter"
            subject = "news"
            notify = []
            delete = "expunge"
            "#,
        );

        assert_eq!(
            d.handle(incoming("Weekly news")).await,
            Some(DeleteAction::Expunge)
        );
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn unmatched_mail_is_neither_notified_nor_deleted() {
        let server = MockServer::start().await;
        let d = dispatcher(&server, TWO_RULES);
        let mut message = incoming("hello");
        message.raw = b"From: friend@example.com\r\nSubject: hello\r\n\r\nhi\r\n".to_vec();

        assert_eq!(d.handle(message).await, None);
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn handled_mail_that_was_sent_is_recorded_in_the_history() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/a"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        ok(&server, "/b").await;
        let history = Arc::new(History::new(10));
        let d = dispatcher(&server, TWO_RULES).with_history(history.clone());

        d.handle(incoming("Wordfence alert")).await;
        let mut unmatched = incoming("hello");
        unmatched.raw = b"From: friend@example.com\r\nSubject: hello\r\n\r\nhi\r\n".to_vec();
        d.handle(unmatched).await;

        let recent = history.recent();
        assert_eq!(recent.len(), 1, "unmatched mail is not recorded");
        let n = &recent[0];
        assert_eq!(
            (n.mailbox.as_str(), n.uid_validity, n.uid),
            ("alerts", 1, 7)
        );
        assert_eq!(n.from, "wordpress@example.com");
        assert_eq!(n.subject, "Wordfence alert");
        assert_eq!(
            n.results,
            [
                NotifierResult {
                    notifier: "a".into(),
                    rule: "wordfence".into(),
                    error: Some("HTTP 500".into()),
                },
                NotifierResult {
                    notifier: "b".into(),
                    rule: "all-wordpress".into(),
                    error: None,
                },
            ]
        );
    }

    #[tokio::test]
    async fn a_rule_without_notifiers_is_not_recorded() {
        let server = MockServer::start().await;
        let history = Arc::new(History::new(10));
        let d = dispatcher(
            &server,
            r#"
            [[rule]]
            name = "newsletter"
            subject = "news"
            notify = []
            "#,
        )
        .with_history(history.clone());

        d.handle(incoming("Weekly news")).await;
        assert!(history.recent().is_empty());
    }

    #[tokio::test]
    async fn send_to_skips_the_rules_and_reports_unknown_names() {
        let server = MockServer::start().await;
        ok(&server, "/b").await;
        let d = dispatcher(&server, TWO_RULES);
        let mail = ParsedMail {
            subject: "deploy finished".into(),
            ..ParsedMail::default()
        };

        let deliveries = d.send_to(&mail, &["b".into(), "nope".into()]).await;

        assert!(deliveries[0].result.is_ok());
        assert!(matches!(deliveries[1].result, Err(SendError::Client(_))));
        let b = bodies(&server, "/b").await;
        assert_eq!(b[0]["title"], "deploy finished");
        assert_eq!(b[0]["rule"], "");
    }
}
