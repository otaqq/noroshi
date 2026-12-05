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
└── tmp/                  # local scratch, not tracked
```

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
