# noroshi-core

Sends notifications from Rust to Slack, Discord, Teams, Google Chat, Telegram or a generic JSON webhook. It is the delivery part of [noroshi](https://github.com/otaqq/noroshi) without the mailbox watcher.

Not on crates.io yet; depend on a git revision:

```toml
[dependencies]
noroshi-core = { git = "https://github.com/otaqq/noroshi", rev = "<commit>" }
```

```rust
use noroshi_core::{Notification, RetryPolicy, Secret, Sender, Target};

let sender = Sender::new(RetryPolicy::default())?; // once; clones share the connections
let target = Target::slack(Secret::new(url))?;     // refuses an empty or malformed URL

let n = Notification::new("Backup failed").body("503 Service Unavailable");
match sender.send(&target, &n).await {
    Ok(()) => {}
    Err(e) if e.is_retryable() => { /* try again later; see e.retry_after() */ }
    Err(e) => eprintln!("{e}"), // never contains the URL
}
```

- `RetryPolicy::default()` retries after 1 s, 5 s and 25 s. `RetryPolicy { delays: vec![] }` makes one attempt.
- Long texts are cut to each app's limit, and mentions in the text do not ping anyone on Discord.
- Needs a Tokio runtime. TLS is rustls with the Mozilla roots compiled in, so it builds as a static musl binary and needs no CA files.

Try it with a real webhook:

```sh
WEBHOOK_URL=https://hooks.slack.com/services/... cargo run -p noroshi-core --example send -- slack "It works"
```

## License

MIT ([LICENSE-MIT](LICENSE-MIT)) or Apache-2.0 ([LICENSE-APACHE](LICENSE-APACHE)), at your option.
