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

## `noroshi` watcher v0.3 (released)

- A rule's `mailbox`, `from` and `subject` take several values ([config.md](config.md), "Several values").

## `noroshi` watcher v0.4 (released)

- Secrets from files: `password_file`, `url_file`, `token_file` ([config.md](config.md), "Secrets in files").
- `poll_seconds` per mailbox, for servers without IDLE.
- A saved change of the configuration is applied without `SIGHUP`; the status page shows why one was refused.

## `noroshi-core` (Rust)

- The delivery part of the watcher split into its own crate, for other Rust applications (design.md, "`noroshi-core` notes"). Used by git revision; crates.io once the interface has settled.

## `noroshi-wp` v0.1 (released)

Design: design.md, "WordPress notes".

1. ~~Shared payload fixtures (`fixtures/payloads/`): notification in, the JSON body of every notifier type out, checked by the Rust tests~~ (done).
2. ~~Plugin skeleton: plugin header, `readme.txt`, PHP and Composer in a container started by `mise` tasks, PHPUnit, WordPress Coding Standards, PHPStan, a CI job over the supported PHP versions~~ (done).
3. ~~Rule matching, run against `fixtures/rules/`~~ (done).
4. ~~Slack, Discord and webhook notifiers, run against `fixtures/payloads/`, sent with `wp_remote_post`~~ (done; the WordPress HTTP transport is tried end to end in step 9).
5. ~~The `wp_mail` filter: collect matched mail, convert HTML, send on `shutdown`~~ (done; settings are read from the option the settings page of step 7 writes).
6. ~~Retry queue with WP-Cron (1, 5, 25 minutes)~~ (done).
7. Settings page: webhook URLs, subject words, test button.
8. ~~End-to-end test in CI: WordPress in Docker, `wp_mail` to a webhook receiver~~ (done: wp-env, `wp/noroshi/e2e/`). Slack and Discord were tried by hand with the settings page's test button.
9. Release `wp-v0.1.0`: a zip on GitHub Releases (`.github/workflows/release-wp.yml`, on a tag `wp-v*`).
10. The WordPress.org plugin directory: reviewed and approved, 0.1.2 published (<https://wordpress.org/plugins/noroshi/>). Later releases are deployed to its SVN by `release-wp.yml`.

## `@noroshi/core` and `noroshi-emdash` v0.1 (released)

1. `@noroshi/core`: rule matching, Slack, Discord and webhook payloads and `fetch` delivery, run against `fixtures/rules/` and `fixtures/payloads/`; `notify()` (released as `core-v0.1.0` on npm).
2. `noroshi-emdash`: a sandboxed plugin on `email:afterSend`, a Block Kit settings page (webhook URLs, subject words, test button), Slack and Discord only, no retries (released as `emdash-v0.1.0` in the EmDash plugin registry).

## `noroshi-wp` and `noroshi-emdash` v0.2 (released)

- Named webhooks, and rules that choose the webhooks to send to, so that different mail goes to different channels (design.md, "WordPress notes" and "EmDash notes").

## Later

- Publish `noroshi-emdash` from GitHub Actions through the registry's release service (by hand so far).
- Try Teams, Google Chat and Telegram against the real services (implemented, but so far only Slack and Discord are tried).
- OAuth2 (XOAUTH2) for Gmail / Microsoft 365 (Microsoft 365 is unsupported until then).
- More notifiers (see notifiers.md, "Candidates for later").
