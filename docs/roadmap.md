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
- systemd unit, Dockerfile and Docker Compose example.
- Release profile tuned for size; footprint measured (README).

## `noroshi` watcher v0.1 (released)

1. ~~Config loading and validation~~ (done).
2. ~~Rule matching~~ (done).
3. ~~Notifiers with retry~~ (done; Slack and Discord tried against the real services).
4. ~~IMAP watch loop~~ (done; tested against Dovecot and a real Gmail mailbox).
5. ~~State file~~ (done).
6. ~~Mail decoding~~ (done).
7. ~~Rule `delete` action~~ (done).
8. ~~`noroshi run`, `check` and `send`~~ (done).
9. ~~Try it for real~~ (done: a Gmail mailbox with an app password — login, IDLE delivery, rule filtering, `delete = "trash"` — and Slack and Discord).
10. ~~systemd unit and Docker Compose example~~ (done; the unit's syscall, memory and socket restrictions were tried with a real Gmail mailbox under a user systemd; `DynamicUser` and the capability settings need a root install, not yet tried).
11. ~~Measure resident memory and binary size~~ (done; numbers in the README, release profile tuned for size).
12. ~~Release automation and container image~~ (done; first release `v0.1.0`).

## `noroshi` watcher v0.2 (released)

1. ~~`[web]` listener: `/healthz` and `noroshi healthcheck`~~ (done).
2. ~~Status page: per mailbox, connection state, last IDLE response, last processed UID~~ (done).
3. ~~Recent notifications on the status page (`web.history` entries in memory)~~ (done).
4. ~~Resend a failed notification~~ (done).
5. ~~Config reload on `SIGHUP`~~ (done).
6. ~~Helm chart~~ (done; published from `v0.2.0`).
7. ~~Release `v0.2.0`: the Compose example gets `[web]` and a health check (`noroshi healthcheck`) with the `0.2` image~~ (done).

## Later

- `noroshi-wp`: `wp_mail` hook, settings page, same fields as config.md.
- `@noroshi/core` and `noroshi-emdash`.
- Try Teams, Google Chat and Telegram against the real services (implemented, but so far only Slack and Discord are tried).
- OAuth2 (XOAUTH2) for Gmail / Microsoft 365 (Microsoft 365 is unsupported until then).
- More notifiers (see notifiers.md, "Candidates for later").
