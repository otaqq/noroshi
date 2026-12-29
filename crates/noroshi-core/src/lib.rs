//! Sends notifications to chat apps: Slack, Discord, Teams, Google Chat,
//! Telegram, or any endpoint that takes a JSON webhook.
//!
//! ```no_run
//! use noroshi_core::{Notification, RetryPolicy, Secret, Sender, Target};
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let sender = Sender::new(RetryPolicy::default())?; // once; clones share the connections
//! let target = Target::slack(Secret::new("https://hooks.slack.com/services/..."))?;
//! let n = Notification::new("Backup failed").body("503 Service Unavailable");
//! if let Err(e) = sender.send(&target, &n).await {
//!     eprintln!("{e} (worth retrying later: {})", e.is_retryable());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! The crate changes nothing process-wide: it installs no rustls provider and
//! no tracing subscriber, and reads no environment variables or files. (reqwest
//! itself honours the usual `HTTP_PROXY`-style proxy settings.)

pub mod payload;
mod secret;
mod sender;
mod target;
pub mod tls;

pub use secret::Secret;
pub use sender::{Notification, RetryPolicy, SendError, Sender};
pub use target::{NotifierKind, Target, TargetError};
