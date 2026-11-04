# noroshi

**Forward alert emails to the chat apps you actually look at.**

Security plugins, cron jobs, and hosting panels love to send alerts by email — and email is exactly where alerts go to be ignored. noroshi picks those messages up and relays them to Slack, Discord, Microsoft Teams, Google Chat, Telegram, or any webhook, within seconds. (*Noroshi* is Japanese for a signal fire: the beacon lit on a hilltop to warn the next one down the line.)

> **Status:** pre-alpha. The layout and the shared configuration spec are in place; nothing is released yet. See [docs/roadmap.md](docs/roadmap.md).

## The family

noroshi is one repository with one configuration model and several front ends, each fitting a different place an alert email can be caught.

| Component | Path | Language | Catches mail by | Status |
|---|---|---|---|---|
| `noroshi` | [crates/noroshi](crates/noroshi) | Rust | Watching any mailbox over IMAP IDLE | planned (first) |
| `noroshi-wp` | [wp/noroshi](wp/noroshi) | PHP | Hooking WordPress `wp_mail` | planned |
| `@noroshi/core` | [packages/core](packages/core) | TypeScript | — (library: call `notify()` yourself, e.g. from Astro) | planned |
| `noroshi-emdash` | [packages/emdash](packages/emdash) | TypeScript | Hooking EmDash `email:afterSend` | planned |

```mermaid
flowchart LR
    subgraph sources["Where the alert email is caught"]
        imap["Mailbox (IMAP IDLE)<br/>noroshi"]
        wp["WordPress wp_mail<br/>noroshi-wp"]
        em["EmDash email hooks<br/>noroshi-emdash"]
        app["Your own code<br/>@noroshi/core"]
    end
    rules{"rules<br/>(from / to / subject match)"}
    subgraph targets["Notifiers"]
        slack[Slack]
        discord[Discord]
        teams[Teams]
        gchat[Google Chat]
        tg[Telegram]
        hook[Generic webhook]
    end
    imap --> rules
    wp --> rules
    em --> rules
    app --> rules
    rules --> slack & discord & teams & gchat & tg & hook
```

All components read the same configuration model — see [docs/config.md](docs/config.md).

## Documentation

- [docs/design.md](docs/design.md) — goals, non-goals, architecture, and the decisions behind them
- [docs/config.md](docs/config.md) — the shared configuration spec (notifiers and rules)
- [docs/notifiers.md](docs/notifiers.md) — how each chat app is addressed
- [docs/development.md](docs/development.md) — toolchain, repository layout, release tags
- [docs/roadmap.md](docs/roadmap.md) — what is done and what is next

## License

Apache License 2.0, except where a component says otherwise. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

| Component | License |
|---|---|
| `noroshi` | Apache-2.0 |
| `@noroshi/core` ([packages/core](packages/core)) | MIT ([packages/core/LICENSE](packages/core/LICENSE)) |
| `noroshi-emdash` ([packages/emdash](packages/emdash)) | MIT ([packages/emdash/LICENSE](packages/emdash/LICENSE)) |
| `noroshi-wp` ([wp/noroshi](wp/noroshi)) | GPL-2.0-or-later ([wp/noroshi/LICENSE](wp/noroshi/LICENSE)) |
