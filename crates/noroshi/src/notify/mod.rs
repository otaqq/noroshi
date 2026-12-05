//! Delivering notifications: one message becomes one HTTP POST per notifier.
//!
//! [`payload`] builds the vendor-specific request; [`Sender`] posts it with a
//! retry policy. Error messages never contain the notifier URL, because the
//! URL is the secret for most chat webhooks (and holds the bot token for Telegram).

pub mod payload;

use std::sync::Arc;
use std::time::Duration;

use crate::config::Notifier;
use payload::Request;

/// What gets sent: one forwarded mail (or one direct `notify()` call).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notification {
    /// The mail subject.
    pub title: String,
    /// The plain-text body.
    pub body: String,
    /// The From address.
    pub from: String,
    /// To and Cc addresses.
    pub to: Vec<String>,
    /// RFC 3339 date of the mail, when known.
    pub date: Option<String>,
    /// Name of the rule that sent the mail to this notifier.
    pub rule: String,
    /// Name of the watched mailbox; `None` outside the watcher.
    pub mailbox: Option<String>,
}

/// How long to wait before each retry. `delays.len()` is the number of retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPolicy {
    pub delays: Vec<Duration>,
}

impl Default for RetryPolicy {
    /// Three retries after 1 s, 5 s and 25 s: about half a minute in total.
    fn default() -> Self {
        RetryPolicy {
            delays: vec![
                Duration::from_secs(1),
                Duration::from_secs(5),
                Duration::from_secs(25),
            ],
        }
    }
}

/// The longest `Retry-After` the sender honours; longer values are capped.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);
/// Per-request timeout.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// How much of an error response body is kept in the error message.
const ERROR_BODY_LIMIT: usize = 300;

/// Why a delivery failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    /// The server answered with a non-2xx status.
    #[error("HTTP {status}: {body}")]
    Status {
        status: u16,
        body: String,
        retry_after: Option<Duration>,
    },
    /// The request did not complete (DNS, TLS, connection, timeout).
    #[error("request failed: {0}")]
    Transport(String),
    /// The HTTP client could not be created.
    #[error("cannot create the HTTP client: {0}")]
    Client(String),
}

impl SendError {
    /// True for errors that may go away on their own: 408, 429, 5xx and transport errors.
    pub fn is_retryable(&self) -> bool {
        match self {
            SendError::Status { status, .. } => *status == 408 || *status == 429 || *status >= 500,
            SendError::Transport(_) => true,
            SendError::Client(_) => false,
        }
    }
}

/// Posts notifications. Cheap to clone; clones share one connection pool.
#[derive(Debug, Clone)]
pub struct Sender {
    client: reqwest::Client,
    retry: RetryPolicy,
}

impl Sender {
    /// Creates a sender that trusts the Mozilla root certificates bundled in
    /// the binary (`webpki-roots`), so it needs no CA files on the host.
    pub fn new(retry: RetryPolicy) -> Result<Sender, SendError> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| SendError::Client(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();

        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("noroshi/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| SendError::Client(error_chain(&e.without_url())))?;
        Ok(Sender { client, retry })
    }

    /// Delivers `n` through `notifier`, retrying retryable failures.
    /// Returns the last error when every attempt failed.
    pub async fn send(&self, notifier: &Notifier, n: &Notification) -> Result<(), SendError> {
        let request = payload::build(&notifier.target, n);
        let mut delays = self.retry.delays.iter();
        loop {
            let err = match self.post(&request).await {
                Ok(()) => return Ok(()),
                Err(e) => e,
            };
            let Some(delay) = delays.next().filter(|_| err.is_retryable()) else {
                return Err(err);
            };
            let wait = match &err {
                SendError::Status {
                    retry_after: Some(after),
                    ..
                } => (*after).min(MAX_RETRY_AFTER).max(*delay),
                _ => *delay,
            };
            tokio::time::sleep(wait).await;
        }
    }

    /// One attempt.
    async fn post(&self, request: &Request) -> Result<(), SendError> {
        let mut builder = self.client.post(request.url.expose()).json(&request.body);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.expose());
        }
        let response = builder
            .send()
            .await
            .map_err(|e| SendError::Transport(error_chain(&e.without_url())))?;

        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let body = response.text().await.unwrap_or_default();
        Err(SendError::Status {
            status: status.as_u16(),
            body: payload::truncate(body.trim(), ERROR_BODY_LIMIT),
            retry_after,
        })
    }
}

/// The error and its sources joined with ": ".
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        text.push_str(": ");
        text.push_str(&s.to_string());
        source = s.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Secret, Target};
    use std::collections::BTreeMap;
    use wiremock::matchers::{body_partial_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn no_wait(retries: usize) -> Sender {
        Sender::new(RetryPolicy {
            delays: vec![Duration::ZERO; retries],
        })
        .unwrap()
    }

    fn webhook(server: &MockServer, headers: BTreeMap<String, Secret>) -> Notifier {
        Notifier {
            name: "hook".into(),
            target: Target::Webhook {
                url: Secret::new(format!("{}/secret-token", server.uri())),
                headers,
            },
        }
    }

    fn sample() -> Notification {
        Notification {
            title: "alert".into(),
            rule: "r".into(),
            ..Default::default()
        }
    }

    #[test]
    fn default_policy_retries_three_times() {
        assert_eq!(RetryPolicy::default().delays.len(), 3);
    }

    #[test]
    fn client_builds_with_the_bundled_roots() {
        assert!(Sender::new(RetryPolicy::default()).is_ok());
    }

    #[tokio::test]
    async fn posts_the_payload_with_headers() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/secret-token"))
            .and(header("authorization", "Bearer t"))
            .and(header("content-type", "application/json"))
            .and(body_partial_json(
                serde_json::json!({ "source": "noroshi", "title": "alert" }),
            ))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        let headers = BTreeMap::from([("Authorization".to_string(), Secret::new("Bearer t"))]);
        no_wait(0)
            .send(&webhook(&server, headers), &sample())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn retries_server_errors_until_success() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(2)
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(202))
            .expect(1)
            .mount(&server)
            .await;
        no_wait(3)
            .send(&webhook(&server, BTreeMap::new()), &sample())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn gives_up_after_the_last_retry() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .expect(3)
            .mount(&server)
            .await;
        let err = no_wait(2)
            .send(&webhook(&server, BTreeMap::new()), &sample())
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "HTTP 500: boom");
    }

    #[tokio::test]
    async fn does_not_retry_client_errors() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(400).set_body_string("invalid_blocks"))
            .expect(1)
            .mount(&server)
            .await;
        let err = no_wait(3)
            .send(&webhook(&server, BTreeMap::new()), &sample())
            .await
            .unwrap_err();
        assert!(!err.is_retryable());
        assert_eq!(err.to_string(), "HTTP 400: invalid_blocks");
    }

    #[tokio::test]
    async fn retries_429_and_reads_retry_after() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        no_wait(1)
            .send(&webhook(&server, BTreeMap::new()), &sample())
            .await
            .unwrap();

        let err = SendError::Status {
            status: 429,
            body: String::new(),
            retry_after: Some(Duration::from_secs(3)),
        };
        assert!(err.is_retryable());
    }

    #[tokio::test]
    async fn transport_errors_do_not_reveal_the_url() {
        // Nothing listens on port 9 of 127.0.0.1 (discard), so the connection is refused.
        let notifier = Notifier {
            name: "hook".into(),
            target: Target::Webhook {
                url: Secret::new("http://127.0.0.1:9/secret-token"),
                headers: BTreeMap::new(),
            },
        };
        let err = no_wait(1).send(&notifier, &sample()).await.unwrap_err();
        assert!(matches!(err, SendError::Transport(_)), "{err:?}");
        let text = err.to_string();
        assert!(!text.contains("secret-token"), "{text}");
        assert!(!text.contains("127.0.0.1"), "{text}");
    }
}
