//! One watch task per configured mailbox, kept in line with the configuration
//! when it is reloaded: unchanged mailboxes keep their connection, new ones
//! start, removed ones stop, and changed ones reconnect.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::task::{AbortHandle, JoinError, JoinSet};

use crate::config::Mailbox;
use crate::live::Live;
use crate::status::{MailboxStatus, Status};
use crate::watch::{Connector, StateStore, WatchOptions, watch};

/// The running watch tasks.
pub struct Watchers<C, S> {
    connector: Arc<C>,
    state: Arc<S>,
    live: Arc<Live>,
    status: Arc<Status>,
    opts: Arc<WatchOptions>,
    tasks: JoinSet<()>,
    running: HashMap<String, Running>,
}

struct Running {
    mailbox: Mailbox,
    status: Arc<MailboxStatus>,
    task: AbortHandle,
}

/// What [`Watchers::apply`] changed, by mailbox name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub started: Vec<String>,
    pub stopped: Vec<String>,
    /// Changed settings: the old connection was dropped and a new one started.
    pub restarted: Vec<String>,
}

impl<C: Connector + 'static, S: StateStore + 'static> Watchers<C, S> {
    pub fn new(
        connector: Arc<C>,
        state: Arc<S>,
        live: Arc<Live>,
        status: Arc<Status>,
        opts: Arc<WatchOptions>,
    ) -> Watchers<C, S> {
        Watchers {
            connector,
            state,
            live,
            status,
            opts,
            tasks: JoinSet::new(),
            running: HashMap::new(),
        }
    }

    /// Makes the running tasks match `mailboxes` and lists them, in this
    /// order, on the status page. A task that is stopped is aborted at once;
    /// a message it was handling at that moment may be notified again by its
    /// successor, as its UID was not saved yet.
    pub fn apply(&mut self, mailboxes: &[Mailbox]) -> Changes {
        let mut changes = Changes::default();
        let mut previous = std::mem::take(&mut self.running);
        let mut listed = Vec::with_capacity(mailboxes.len());
        for m in mailboxes {
            let running = match previous.remove(&m.name) {
                Some(r) if r.mailbox == *m => r,
                Some(r) => {
                    r.task.abort();
                    changes.restarted.push(m.name.clone());
                    self.spawn(m)
                }
                None => {
                    changes.started.push(m.name.clone());
                    self.spawn(m)
                }
            };
            listed.push(running.status.clone());
            self.running.insert(m.name.clone(), running);
        }
        let mut stopped: Vec<(String, Running)> = previous.into_iter().collect();
        stopped.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, r) in stopped {
            r.task.abort();
            changes.stopped.push(name);
        }
        self.status.set_mailboxes(listed);
        changes
    }

    fn spawn(&mut self, m: &Mailbox) -> Running {
        let status = Arc::new(MailboxStatus::new(m));
        let (mailbox, connector, state, live, task_status, opts) = (
            m.clone(),
            self.connector.clone(),
            self.state.clone(),
            self.live.clone(),
            status.clone(),
            self.opts.clone(),
        );
        let task = self.tasks.spawn(async move {
            watch(
                &mailbox,
                connector.as_ref(),
                live.as_ref(),
                state.as_ref(),
                &task_status,
                &opts,
            )
            .await;
        });
        Running {
            mailbox: m.clone(),
            status,
            task,
        }
    }

    /// The number of running tasks.
    pub fn len(&self) -> usize {
        self.running.len()
    }

    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// Waits until a task ends by itself, which is a panic: `watch` never
    /// returns. Tasks stopped by [`apply`](Self::apply) are skipped. Never
    /// resolves while no task runs.
    pub async fn ended(&mut self) -> JoinError {
        loop {
            match self.tasks.join_next().await {
                Some(Err(e)) if e.is_cancelled() => continue,
                Some(Err(e)) => return e,
                Some(Ok(())) => continue,
                None => std::future::pending::<()>().await,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::dispatch::Dispatcher;
    use crate::status::Connection;
    use crate::watch::{MemoryStateStore, TlsConnector};
    use noroshi_core::{RetryPolicy, Secret, Sender};
    use std::time::Duration;

    /// A mailbox on a port nobody listens on: its watcher keeps retrying.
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

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn watchers() -> (Watchers<TlsConnector, MemoryStateStore>, Arc<Status>) {
        let config = Config::from_toml_str("", |_| None).unwrap();
        let live = Live::new(
            Dispatcher::new(
                &config,
                Sender::new(RetryPolicy { delays: vec![] }).unwrap(),
            ),
            vec![],
        );
        let status = Arc::new(Status::new(&[], 10));
        let w = Watchers::new(
            Arc::new(TlsConnector::new().unwrap()),
            Arc::new(MemoryStateStore::default()),
            Arc::new(live),
            status.clone(),
            Arc::new(WatchOptions {
                backoff_min: Duration::from_millis(50),
                backoff_max: Duration::from_millis(50),
                ..WatchOptions::default()
            }),
        );
        (w, status)
    }

    fn names(status: &Status) -> Vec<String> {
        status.mailboxes().iter().map(|m| m.name.clone()).collect()
    }

    #[tokio::test]
    async fn apply_starts_stops_and_restarts_only_what_changed() {
        let (mut w, status) = watchers();
        let port = free_port();
        let (a, b, c) = (mailbox("a", port), mailbox("b", port), mailbox("c", port));

        let first = w.apply(&[a.clone(), b.clone()]);
        assert_eq!(first.started, ["a", "b"]);
        assert_eq!(names(&status), ["a", "b"]);
        let a_status = status.mailboxes()[0].clone();

        let b_changed = Mailbox {
            folder: "Alerts".into(),
            ..b.clone()
        };
        let second = w.apply(&[c.clone(), b_changed, a.clone()]);
        assert_eq!(
            second,
            Changes {
                started: vec!["c".into()],
                stopped: vec![],
                restarted: vec!["b".into()],
            }
        );
        assert_eq!(names(&status), ["c", "b", "a"], "configuration order");
        assert!(
            Arc::ptr_eq(&status.mailboxes()[2], &a_status),
            "an unchanged mailbox keeps its watcher and status"
        );
        assert_eq!(status.mailboxes()[1].folder, "Alerts");

        let third = w.apply(&[a]);
        assert_eq!(third.stopped, ["b", "c"]);
        assert_eq!(names(&status), ["a"]);
        assert_eq!(w.len(), 1);
    }

    #[tokio::test]
    async fn stopped_tasks_are_not_reported_as_ended() {
        let (mut w, _) = watchers();
        let port = free_port();
        w.apply(&[mailbox("a", port), mailbox("b", port)]);
        w.apply(&[]);
        assert!(w.is_empty());
        let ended = tokio::time::timeout(Duration::from_millis(200), w.ended()).await;
        assert!(ended.is_err(), "nothing ended by itself");
    }

    #[tokio::test]
    async fn the_watchers_report_to_the_listed_statuses() {
        let (mut w, status) = watchers();
        w.apply(&[mailbox("a", free_port())]);
        let a = status.mailboxes()[0].clone();
        for _ in 0..100 {
            if matches!(a.view().connection, Connection::Retrying { .. }) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the watcher never reported: {:?}", a.view());
    }
}
