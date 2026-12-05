# Development

## Toolchain

Tools are managed with [mise](https://mise.jdx.dev/) (`mise.toml` at the repository root).

```bash
mise install
```

| Tool | Used by |
|---|---|
| Rust | `crates/noroshi` |
| Node.js | `packages/*` |
| PHP | `wp/noroshi` (added to `mise.toml` when that work starts) |

## Repository layout

```
noroshi/
├── Cargo.toml            # Rust workspace
├── crates/noroshi/       # IMAP watcher (binary)
├── packages/core/        # @noroshi/core (TypeScript library)
├── packages/emdash/      # noroshi-emdash (EmDash plugin)
├── wp/noroshi/           # noroshi-wp (WordPress plugin)
├── docs/                 # shared specs and design
├── fixtures/             # shared test fixtures run by every implementation
│   ├── rules/            #   rule matching cases (JSON)
│   └── mail/             #   raw mail (.eml, CRLF kept by .gitattributes) and expected fields (JSON)
└── tmp/                  # local scratch, not tracked
```

## Tests

```bash
cargo test                 # unit tests, including the shared fixtures
```

### IMAP tests

The watcher tests talk to a real IMAP server: [GreenMail](https://greenmail-mail-test.github.io/greenmail/) in Docker, which accepts any login and creates the account on first use. They are `#[ignore]`d in a plain `cargo test`.

```bash
mise run greenmail-up      # IMAP on 127.0.0.1:3143 (plain text)
mise run test-imap         # cargo test -p noroshi watch:: -- --ignored
mise run greenmail-down
```

Set `NOROSHI_TEST_IMAP=host:port` to use another server. GreenMail has IDLE, MOVE and UIDPLUS but not SPECIAL-USE, so the `delete = "trash"` tests will need a server that has it (e.g. Dovecot).

`tls_connector_verifies_a_public_server_with_the_bundled_roots` connects to `imap.gmail.com:993` (greeting only, no login) to check TLS with the bundled roots; it needs network access and is skipped by `test-imap`.

## Release tags

Each component is versioned and released independently, with a prefixed tag:

| Component | Tag | Publishes to |
|---|---|---|
| `noroshi` | `noroshi-v0.1.0` | GitHub Releases (via `dist`), container registry |
| `@noroshi/core` | `core-v0.1.0` | npm |
| `noroshi-emdash` | `emdash-v0.1.0` | npm |
| `noroshi-wp` | `wp-v0.1.0` | GitHub Releases; WordPress.org plugin SVN (deploying only `wp/noroshi/`) |

## Conventions

- Everything in the repository is written in English.
- Licenses: Apache-2.0 by default (root `LICENSE`). `wp/noroshi/` is GPL-2.0-or-later with its own `LICENSE`, since it is combined with WordPress (GPL) and published to the WordPress.org directory. `packages/core/` and `packages/emdash/` are MIT with their own `LICENSE`, matching EmDash, so core can be bundled into the plugin without extra notices. Declare the license in each manifest too (`Cargo.toml`, `package.json`, the plugin header's `License:`, and `license` in `emdash-plugin.jsonc`, which the EmDash registry requires as an SPDX expression).
- A change to configuration fields starts in [config.md](config.md), then lands in every implementation.
