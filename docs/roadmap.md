# Roadmap

## Done

- Repository layout, license, shared docs (design, config spec, notifiers).
- Rust workspace with an empty `noroshi` binary crate.

## Next: `noroshi` watcher v0.1

1. Config loading and validation (`mailbox`, `notifier`, `rule`), including `*_env` secrets.
2. Rule matching (pure, unit-tested; fixtures reusable by the other implementations).
3. Notifiers: `slack`, `discord`, `webhook` first; then `teams`, `google-chat`, `telegram`.
4. IMAP: connect (TLS), fetch unseen since last UID, IDLE loop with re-issue and reconnect backoff.
5. State file for last processed UID / UIDVALIDITY.
6. `noroshi check` (validate config, test connections) and `noroshi send` (send a test notification; also the CLI integration path).
7. Measure resident memory and binary size; record the numbers in the README.
8. Release automation with `dist`; container image.

## Later

- `noroshi-wp`: `wp_mail` hook, settings page, same fields as config.md.
- `@noroshi/core` and `noroshi-emdash`.
- Shared test fixtures (mail samples → expected notification) run by all three implementations.
- OAuth2 (XOAUTH2) for Gmail / Microsoft 365.
- More notifiers (see notifiers.md, "Candidates for later").
