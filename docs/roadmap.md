# Roadmap

## Done

- Repository layout, license, shared docs (design, config spec, notifiers).
- Rust workspace with an empty `noroshi` binary crate.
- Watcher spec: no seen flag, rule `delete`, web UI, deployment targets.
- `noroshi` library: config loading and validation; rule matching with shared fixtures (`fixtures/rules/`).
- Notifiers: payloads for all six types and delivery with retry.
- IMAP watch loop: TLS, `BODY.PEEK[]` fetch after the last UID, IDLE with re-issue, reconnect backoff.
- State file per mailbox, replaced atomically.
- Mail decoding to UTF-8 with shared fixtures (`fixtures/mail/`), including ISO-2022-JP and Shift_JIS.
- Rule `delete` action: `trash` via SPECIAL-USE and `UID MOVE`, `expunge` via `UID EXPUNGE`. IMAP tests run against Dovecot.
- Command line: `noroshi run`, `check` and `send`.

## Next: `noroshi` watcher v0.1

1. ~~Config loading and validation~~ (done).
2. ~~Rule matching~~ (done).
3. ~~Notifiers with retry~~ (done; not yet tried against the real services).
4. ~~IMAP watch loop~~ (done; tested against Dovecot; a real Gmail login with an app password not yet tried).
5. ~~State file~~ (done).
6. ~~Mail decoding~~ (done).
7. ~~Rule `delete` action~~ (done).
8. ~~`noroshi run`, `check` and `send`~~ (done).
9. Try it for real: a Gmail mailbox with an app password, and each chat service. Done: Gmail login, IDLE delivery and rule filtering; Slack and Discord. Left: Teams, Google Chat, Telegram, and `delete` on Gmail.
10. systemd unit and Docker Compose example.
11. Measure resident memory and binary size; record the numbers in the README.
12. Release automation with `dist`; container image.

## Then: v0.2

- Web UI: status, recent notifications, resend; `/healthz` and `noroshi healthcheck`.
- Helm chart.
- Config reload on `SIGHUP`.

## Later

- `noroshi-wp`: `wp_mail` hook, settings page, same fields as config.md.
- `@noroshi/core` and `noroshi-emdash`.
- OAuth2 (XOAUTH2) for Gmail / Microsoft 365 (Microsoft 365 is unsupported until then).
- More notifiers (see notifiers.md, "Candidates for later").
