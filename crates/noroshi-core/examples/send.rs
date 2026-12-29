//! Sends one notification, without retries:
//!
//! ```sh
//! WEBHOOK_URL=https://hooks.slack.com/services/... cargo run -p noroshi-core --example send -- slack "It works"
//! ```

use std::process::ExitCode;

use noroshi_core::{Notification, RetryPolicy, Secret, Sender, Target};

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(kind), Ok(url)) = (args.next(), std::env::var("WEBHOOK_URL")) else {
        eprintln!("usage: WEBHOOK_URL=... send slack|discord [TITLE]");
        return ExitCode::from(2);
    };
    let title = args.next().unwrap_or_else(|| "noroshi-core".into());
    match send(&kind, Secret::new(url), &title).await {
        Ok(()) => {
            println!("sent");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn send(kind: &str, url: Secret, title: &str) -> Result<(), Box<dyn std::error::Error>> {
    let target = match kind {
        "slack" => Target::slack(url)?,
        "discord" => Target::discord(url)?,
        other => return Err(format!("unknown type \"{other}\"").into()),
    };
    let sender = Sender::new(RetryPolicy { delays: vec![] })?;
    let n = Notification::new(title).body("Sent by the noroshi-core example.");
    sender.send(&target, &n).await?;
    Ok(())
}
