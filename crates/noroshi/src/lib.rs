//! noroshi: watch IMAP mailboxes and forward matching mail to chat notifiers.

pub mod check;
pub mod config;
pub mod dispatch;
pub mod live;
pub mod mail;
pub mod notify;
pub mod resend;
pub mod rules;
pub mod state;
pub mod status;
pub mod tls;
pub mod watch;
pub mod watchers;
pub mod web;
