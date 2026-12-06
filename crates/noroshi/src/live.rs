//! The parts of the configuration that a reload (`SIGHUP`) replaces while the
//! watcher runs: the rules and notifiers (as a [`Dispatcher`]) and the
//! mailboxes. Watchers and resends read the current version for each message.

use std::sync::{Arc, RwLock};

use crate::config::{DeleteAction, Mailbox};
use crate::dispatch::Dispatcher;
use crate::watch::{Handler, Incoming};

/// The current version, replaced as a whole.
#[derive(Debug)]
pub struct Live {
    current: RwLock<Arc<Current>>,
}

/// One version of the replaceable configuration.
#[derive(Debug)]
pub struct Current {
    pub dispatcher: Dispatcher,
    pub mailboxes: Vec<Mailbox>,
}

impl Live {
    pub fn new(dispatcher: Dispatcher, mailboxes: Vec<Mailbox>) -> Live {
        Live {
            current: RwLock::new(Arc::new(Current {
                dispatcher,
                mailboxes,
            })),
        }
    }

    /// The current version. A message being handled keeps the version it
    /// started with.
    pub fn current(&self) -> Arc<Current> {
        self.current.read().unwrap().clone()
    }

    /// Replaces the current version.
    pub fn replace(&self, dispatcher: Dispatcher, mailboxes: Vec<Mailbox>) {
        *self.current.write().unwrap() = Arc::new(Current {
            dispatcher,
            mailboxes,
        });
    }
}

impl Handler for Live {
    /// Hands the message to the current [`Dispatcher`].
    async fn handle(&self, message: Incoming) -> Option<DeleteAction> {
        let current = self.current();
        current.dispatcher.handle(message).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::notify::{RetryPolicy, Sender};
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn dispatcher(text: &str) -> Dispatcher {
        let config = Config::from_toml_str(text, |_| None).unwrap();
        Dispatcher::new(
            &config,
            Sender::new(RetryPolicy { delays: vec![] }).unwrap(),
        )
    }

    fn incoming(subject: &str) -> Incoming {
        Incoming {
            mailbox: "alerts".into(),
            uid_validity: 1,
            uid: 1,
            raw: format!("Subject: {subject}\r\n\r\nbody\r\n").into_bytes(),
        }
    }

    #[tokio::test]
    async fn messages_go_through_the_rules_of_the_current_version() {
        let hook = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&hook)
            .await;
        let config = |subject: &str| {
            format!(
                r#"
                [[notifier]]
                name = "hook"
                type = "webhook"
                url = "{}/hook"

                [[rule]]
                name = "r"
                subject = "{subject}"
                notify = ["hook"]
                delete = "trash"
                "#,
                hook.uri()
            )
        };
        let live = Live::new(dispatcher(&config("first")), vec![]);
        assert_eq!(
            live.handle(incoming("first alert")).await,
            Some(DeleteAction::Trash)
        );

        live.replace(dispatcher(&config("second")), vec![]);
        assert_eq!(live.handle(incoming("first alert")).await, None);
        assert_eq!(
            live.handle(incoming("second alert")).await,
            Some(DeleteAction::Trash)
        );
        assert_eq!(hook.received_requests().await.unwrap().len(), 2);
    }
}
