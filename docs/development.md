# Development

## Toolchain

Tools are managed with [mise](https://mise.jdx.dev/) (`mise.toml` at the repository root).

```bash
mise install
```

| Tool | Used by |
|---|---|
| Rust | `crates/*` |
| Node.js, pnpm | `packages/*`, a pnpm workspace (`pnpm-workspace.yaml`, `package.json` at the root) |
| PHP, Composer | `wp/noroshi`, in a container (`wp/noroshi/dev/Dockerfile`, PHP 7.4 by default) started by the `wp-*` tasks, so the host needs only Docker |

## Repository layout

```
noroshi/
├── Cargo.toml            # Rust workspace
├── crates/noroshi/       # IMAP watcher (binary and library crate)
│   ├── Dockerfile        #   container image (static musl binary on scratch); build context is the repository root
│   ├── deploy/           #   systemd unit, Docker Compose example, Helm chart, example config
│   └── dev/              #   files for local development (IMAP test server config)
├── crates/noroshi-core/  # delivery to the chat apps (library crate), used by the watcher and by other Rust applications
├── packages/core/        # @noroshi/core (TypeScript library, no runtime dependencies, only `fetch`)
├── packages/emdash/      # noroshi-emdash (EmDash sandboxed plugin; emdash-plugin.jsonc is its manifest, core is a devDependency so the bundle inlines it)
│   ├── assets/           #   the registry listing's icon, banner and screenshot
│   └── dev/              #   the screenshot script
├── wp/noroshi/           # noroshi-wp (WordPress plugin); composer.json is for development tools only
│   ├── dev/              #   PHP image for development and CI, the screenshot script
│   └── .wordpress-org/   #   the directory page's icons, banners and screenshots (SVN assets/), not in the zip
├── images/               # icon.svg and banner.svg shared by every package (the watcher's favicon, the plugin pages)
├── docs/                 # shared specs and design
├── fixtures/             # shared test fixtures run by every implementation
│   ├── rules/            #   rule matching cases (JSON)
│   ├── payloads/         #   notifier request bodies (JSON)
│   └── mail/             #   raw mail (.eml, CRLF kept by .gitattributes) and expected fields (JSON)
└── tmp/                  # local scratch, not tracked
```

## Tests

```bash
cargo test                 # unit tests, including the shared fixtures
```

The shared fixtures in `fixtures/` are language-neutral JSON, run by every implementation: `rules/` (which rules match and what they notify), `mail/` (decoding, watcher only) and `payloads/` (the request body each notifier type sends for a notification). In `payloads/`, a long string may be written as `{"repeat": "…", "times": n}`, and the `expect` bodies are generated from the Rust implementation: after changing a payload or adding a case, run `NOROSHI_BLESS=1 cargo test -p noroshi-core shared_payload_fixtures` and review the diff.

The TypeScript packages:

```bash
mise run js-install            # once, and after changing a package.json
mise run js-test               # Vitest; core runs the shared rules/ and payloads/ fixtures, the EmDash plugin runs in EmDash's test host (workerd, no site or database needed)
mise run js-check              # tsc --noEmit
```

In `packages/emdash`, `pnpm bundle` builds and validates the tarball the registry would get (`dist/noroshi-X.Y.Z.tar.gz`); `pnpm dev` rebuilds on save for a local EmDash site.

The WordPress plugin:

```bash
mise run wp-composer install   # once: PHPUnit, the WordPress test library, WordPress Coding Standards, PHPCompatibility, PHPStan
mise run wp-db-up              # MySQL 8.4 for the tests inside WordPress (127.0.0.1:13306); mise run wp-db-down stops it
mise run wp-test               # PHPUnit: unit tests, then tests inside WordPress
mise run wp-lint               # coding standards and PHPStan
mise run wp-env-start          # WordPress with the plugin at http://localhost:8888/wp-admin (admin / password); wp-env-stop stops it
mise run wp-e2e                # E2E on the wp-env tests site (:8889): a password reset mail in a real web request is forwarded to e2e/receiver/
mise run wp-assets             # after changing images/: regenerate the icons and banners in .wordpress-org/ (needs rsvg-convert)
mise run wp-screenshot         # retake .wordpress-org/screenshot-1.png of the settings page (needs wp-env-start and Chrome)
mise run wp-plugin-check       # Plugin Check on the files the zip ships; the WordPress.org submission runs the same checks. Errors block it, warnings do not
mise run wp-fix                # fix what the coding standards can fix by themselves
PHP_VERSION=8.5 mise run wp-test
```

Unit tests (`tests/`) run without WordPress. Tests inside WordPress (`tests/WordPress/`, `phpunit-wp.xml.dist`) start WordPress with the plugin through `wp-phpunit`, and drop and recreate the tables of their database on every run. To use another MySQL, set `WP_TESTS_DB_HOST`, `WP_TESTS_DB_NAME`, `WP_TESTS_DB_USER` and `WP_TESTS_DB_PASSWORD`. CI runs them with the latest WordPress on PHP 7.4, 8.3 and 8.5; older WordPress versions are not tested.

### IMAP tests

The watcher tests talk to a real IMAP server: Dovecot in Docker (`dovecot/dovecot`), with [crates/noroshi/dev/dovecot/noroshi-test.conf](../crates/noroshi/dev/dovecot/noroshi-test.conf) added to allow plain-text login and to mark a `Trash` folder with SPECIAL-USE `\Trash`. Any user name logs in with the password `pw`, and each test uses a fresh account. Dovecot has everything the watcher uses: IDLE, MOVE, UIDPLUS and SPECIAL-USE. The tests are `#[ignore]`d in a plain `cargo test`.

```bash
mise run imap-up           # IMAP on 127.0.0.1:3143 (plain text)
mise run test-imap         # cargo test -p noroshi watch:: -- --ignored
mise run imap-down
```

Set `NOROSHI_TEST_IMAP=host:port` to use another server with the same setup.

One of them runs the whole path `noroshi run` wires up (watch, rules, a webhook notifier on a local mock server, delete), so a failed notification is shown to keep the message in the mailbox.

`tls_connector_verifies_a_public_server_with_the_bundled_roots` connects to `imap.gmail.com:993` (greeting only, no login) to check TLS with the bundled roots; it needs network access and is skipped by `test-imap`.

## Release tags

Each component is versioned and released independently. The Rust watcher, the main component, takes plain version tags; the others take a prefix:

| Component | Tag | Publishes to |
|---|---|---|
| `noroshi` | `v0.1.0` | GitHub Releases, ghcr.io |
| `@noroshi/core` | `core-v0.1.0` | npm |
| `noroshi-emdash` | `emdash-v0.1.0` | the EmDash plugin registry (not npm; the plugin bundles core) |
| `noroshi-wp` | `wp-v0.1.0` | GitHub Releases and the WordPress.org plugin directory (SVN) |

`noroshi-core` has no tag of its own: it is not on crates.io, and applications depend on a git revision (see its [README](../crates/noroshi-core/README.md)).

### Releasing `noroshi`

1. Set `version` in `crates/noroshi/Cargo.toml` and both `version` and `appVersion` in `crates/noroshi/deploy/helm/Chart.yaml`, update the version in the README's download example and the image tag in the Compose example, and commit.
2. Push a tag `vX.Y.Z` (or `vX.Y.Z-rc.N` for a pre-release). `.github/workflows/release.yml` then, on GitHub only:
   - checks that the tag matches `Cargo.toml`;
   - per architecture, on a native runner (x86_64, aarch64): builds the `builder` stage of `crates/noroshi/Dockerfile`, runs the tests in it, and takes the static musl binary out of it; the archive holds the binary, `LICENSE`, `NOTICE`, the README, the systemd unit and the example configuration;
   - builds the `release` stage for linux/amd64 and linux/arm64 from those same binaries (no emulation) and pushes `ghcr.io/otaqq/noroshi` as `X.Y.Z`, `X.Y` and `latest`, with provenance and SBOM; a pre-release gets only its own version;
   - packages the Helm chart and pushes it to `oci://ghcr.io/otaqq/charts/noroshi` with the same version;
   - creates the GitHub Release with the archives and `SHA256SUMS`, marked as a pre-release for `-rc` and similar.
3. The first time, check that the `noroshi` and `charts/noroshi` packages are public in the GitHub package settings.

The tag pattern `v*.*.*` matches only tags that start with `v`, so the other components' prefixed tags (`wp-v…`, `core-v…`, `emdash-v…`) do not start this release. Archives are named `noroshi-vX.Y.Z-<target>.tar.gz`.

### Releasing `@noroshi/core`

1. Set `version` in `packages/core/package.json` and commit.
2. Push a tag `core-vX.Y.Z` (or `core-vX.Y.Z-rc.N`). `.github/workflows/release-core.yml` then, on GitHub only: checks that the tag matches `package.json`, type checks and tests the package, packs it with `pnpm pack` (which builds `dist/` with `tsconfig.build.json` and swaps in `publishConfig.exports`, pointing at `dist/` instead of the TypeScript sources the workspace uses), publishes that tarball to npm with Trusted Publishing, and creates the GitHub Release `core:X.Y.Z` with the same tarball. A pre-release goes to the npm dist-tag `next`.
3. npm side: the `noroshi` organization owns the `@noroshi` scope. npm sets up a Trusted Publisher only in the settings of a package that exists, so 0.1.0 was published by hand (`pnpm pack`, then `npm publish` of the tarball), and the workflow skips a version that is on npm already. The Trusted Publisher (Packages → `@noroshi/core` → Settings → Trusted publishing: GitHub Actions, `otaqq`, `noroshi`, `release-core.yml`, and under Allowed actions tick **Allow npm publish**; left unticked, only `npm stage publish` is allowed and the workflow fails with `403 … OIDC permission denied for this action`) expires unless a publish uses it within 2 days, so add it just before pushing the next tag. No token is stored; npm adds provenance.

Inside `src/`, relative imports end in `.js`, so the emitted JavaScript and declarations resolve as they are.

### Releasing `noroshi-wp`

1. Set the version in the plugin header of `wp/noroshi/noroshi.php` (`Version:`) and in `readme.txt` (`Stable tag:`, which names the version the directory shows), add the changes under `== Changelog ==`, update `Tested up to:` if needed, and commit.
2. Push a tag `wp-vX.Y.Z` (or `wp-vX.Y.Z-rc.N` for a pre-release). `.github/workflows/release-wp.yml` then, on GitHub only:
   - checks that the tag matches `Version:`, and, for a release, that `Stable tag:` matches too;
   - zips `noroshi.php`, `src/`, `readme.txt` and `LICENSE` in a `noroshi/` folder;
   - for a release (not a pre-release), commits the same files to the directory's SVN (`https://plugins.svn.wordpress.org/noroshi`) as `trunk/` and `tags/X.Y.Z` in one commit, and `.wordpress-org/` as `assets/` (with the images' `svn:mime-type` set), with [10up/action-wordpress-plugin-deploy](https://github.com/10up/action-wordpress-plugin-deploy). A version that is in SVN already is skipped, so a failed run can be run again;
   - creates the GitHub Release `wp:X.Y.Z` with the zip, the translations and `SHA256SUMS`, marked as a pre-release for `-rc` and similar.
3. Import the translations of the GitHub Release on translate.wordpress.org, signed in as an editor of the plugin's Japanese translation, with status Current: `noroshi-ja.po` in [Stable](https://translate.wordpress.org/projects/wp-plugins/noroshi/stable/ja/default/) and `noroshi-readme-ja.po` in [Stable Readme](https://translate.wordpress.org/projects/wp-plugins/noroshi/stable-readme/ja/default/). There is no known API for this, so it stays a step by hand. `webhook` → `Webhook` gets a warning about its first letter and stays Waiting until it is approved by hand. The directory page changes at once; sites get the language pack when WordPress.org has built it.
4. The repository secrets `SVN_USERNAME` (`otaqq`) and `SVN_PASSWORD` hold the SVN credentials. The password is not the WordPress.org login: it is made under the profile's Account & Security → SVN credentials.

The Japanese translations are in `wp/noroshi/translations/`: `noroshi-ja.po` for the code, `noroshi-readme-ja.po` for `readme.txt`. They are not in the zip, since WordPress.org provides translations itself. A changed text needs its translation in the same commit: `composer test` (`TranslationsTest`) fails and lists the texts that are not translated and the translations that are not used any more, and checks that placeholders and links are kept. It takes the code's texts with WordPress's own extractor (`wp i18n make-pot`), and splits `readme.txt` as translate.wordpress.org does. A translation corrected on the site has to be brought back to these files.

The directory page (description, FAQ, screenshots' captions) comes from `readme.txt` in the stable tag, and its images from `assets/`; both change only with a release. Version 0.1.2 was the first in the directory, committed by hand.

### Releasing `noroshi-emdash`

1. Set `version` in `packages/emdash/package.json` (the manifest takes it from there) and commit.
2. In `packages/emdash`, once per machine: `pnpm run login -- otaqq.bsky.social` (atproto OAuth in the browser; the manifest's `publisher` is that account's DID). Then `pnpm run publish`: it builds and validates the bundle, uploads it and the listing images of `release.artifacts` to the account's PDS, and creates the release record in the registry. Versions are immutable.
3. Push a tag `emdash-vX.Y.Z` on the published commit, once the registry has checked the release (`pnpm exec emdash-plugin info otaqq.bsky.social noroshi --version X.Y.Z`). `.github/workflows/release-emdash.yml` checks that the tag matches `package.json` and creates the GitHub Release `emdash:X.Y.Z`, pointing at the registry page. No tarball is attached: the registry verifies its own checksum, and one rebuilt in CI need not match it.

So far releases are published by hand. The registry can also publish from GitHub Actions (`pnpm run release:setup` generates a workflow), with a passkey, a delegation to its release service and an approved workflow; its workflow reads tags `<slug>@<version>`, so it would need adapting to `emdash-v*`.

The registry page's text (description, installation, FAQ, changelog) is in `packages/emdash/listing/`, named by `sections` in the manifest. Add the version's entry to `changelog.md` before publishing. A change to it, or to the name, description, keywords, license, author or security contact, goes live with `pnpm exec emdash-plugin update-package` (a dry-run that prints the diff; add `--yes` to write it), without a release: `pnpm run publish` keeps what the registry already has for these.

The listing images live in `packages/emdash/assets/`: `mise run emdash-assets` renders the icon and banner from `images/`, and `mise run emdash-screenshot` retakes the settings page on a local EmDash dev site with the plugin installed (a site made with `npm create emdash@latest` for Node, with `@emdash-cms/sandbox-workerd` as `sandboxRunner` and the plugin in `sandboxed`).

### CI

- `ci.yml` (push to `main`, pull requests, by hand): format, clippy and tests, with `noroshi-core` also tested on its own, so that it does not lean on features only the watcher turns on; the IMAP tests against Dovecot; the image (starts, keeps retrying a mailbox that refuses connections, answers its health check, stops with status 0 on SIGTERM); the systemd unit, installed as the README says (passes `systemd-analyze verify`, `noroshi check` runs in the same sandbox, the service starts, answers its health check, reloads on SIGHUP and stops with status 0, and an invalid configuration is not restarted; GitHub only, as other CI services run jobs in a container without systemd); the Compose example, set up as the README says with the image just built under the tag it names (gets healthy, `noroshi check` passes, SIGHUP reloads, so does a saved change, stops with status 0); the Helm chart (versions match `Cargo.toml`, lint, rendered manifests checked with kubeconform, installed on a kind cluster with the image just built and the health check run in the Pod); the WordPress plugin (PHPUnit on PHP 7.4, 8.3 and 8.5, coding standards and PHPStan on 7.4, E2E in wp-env); the TypeScript packages (`pnpm -r typecheck` and `pnpm -r test` on a frozen lockfile); tests and the image on native arm64 (GitHub only).
- `security.yml` (push to `main`, pull requests, Mondays, by hand): Trivy on the image and the repository and `cargo audit` on `Cargo.lock`. On GitHub the results go to code scanning; elsewhere they are reported as an issue.

## Conventions

- Everything in the repository is written in English.
- Each component keeps its own build, deployment and development files in its directory (`crates/noroshi/`, `packages/*/`, `wp/noroshi/`). The root holds only what is shared — `docs/`, `fixtures/`, license files, `mise.toml` — and the language workspace manifests (`Cargo.toml`, `package.json` with `pnpm-workspace.yaml`), where cargo and pnpm expect them.
- Licenses: Apache-2.0 by default (root `LICENSE`). `crates/noroshi-core/` is MIT or Apache-2.0, as is usual for Rust libraries, with both texts in its directory. `wp/noroshi/` is GPL-2.0-or-later with its own `LICENSE`, since it is combined with WordPress (GPL) and published to the WordPress.org directory. `packages/core/` and `packages/emdash/` are MIT with their own `LICENSE`, matching EmDash, so core can be bundled into the plugin without extra notices. Declare the license in each manifest too (`Cargo.toml`, `package.json`, the plugin header's `License:`, and `license` in `emdash-plugin.jsonc`, which the EmDash registry requires as an SPDX expression).
- A change to configuration fields starts in [config.md](config.md), then lands in every implementation.
