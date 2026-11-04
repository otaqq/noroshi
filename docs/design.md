# Design

## Problem

Many tools only know how to alert by email: WordPress security plugins (Wordfence and friends), cron, backup jobs, hosting control panels, monitoring on shared hosting where nothing else can be installed. Those emails land in an inbox next to newsletters and are noticed hours later, if at all.

noroshi relays such emails to a chat app quickly, with filtering so that only alerts — not every message — are forwarded.

## Goals

- **Fast:** an alert reaches chat within seconds of being sent or received (IMAP IDLE, not polling, where the server supports it).
- **Small and boring to run:** the mailbox watcher is a single static binary with a small, steady memory footprint, suitable for a tiny VPS, a NAS, or a container.
- **One configuration model** across every component, so that docs, examples and mental models carry over.
- **Major chat apps out of the box,** plus a generic webhook for everything else.
- **No message content leaves except to the configured notifiers.** No telemetry.

## Non-goals

- Not a mail server, not an MTA, not a mailing-list manager.
- Not a two-way bridge: chat replies are not turned back into email.
- Not a general notification hub with retries queues, escalation policies and on-call schedules. Use a real incident tool for that; noroshi can feed it via webhook.
- No per-language ports of the library beyond PHP (WordPress) and TypeScript (EmDash / Astro / Node). Anything else uses the watcher or the generic CLI path — see *Scope boundary* below.

## Components

| Component | Where it catches mail | Why it exists |
|---|---|---|
| `noroshi` (Rust) | Any mailbox via IMAP IDLE | The universal path. Works with anything that can send email, including systems you cannot modify. |
| `noroshi-wp` (PHP) | WordPress `wp_mail` | Shared hosting usually cannot run a daemon; a plugin can. Also the fastest path: no mailbox round trip. |
| `@noroshi/core` (TS) | — | Notifier and rule implementation for JavaScript runtimes. Frameworks without a mail hook (Astro, plain Node) call `notify()` directly. |
| `noroshi-emdash` (TS) | EmDash `email:afterSend` | Thin adapter from EmDash's email hooks to `@noroshi/core`. |

### `@noroshi/core` portability

`@noroshi/core` must run unchanged on every server-side JavaScript runtime: Node.js, Bun, Deno, Cloudflare Workers (and workerd), and edge/serverless functions (Vercel, Netlify). That covers Express, Next.js (server side), Astro SSR, Nuxt, SvelteKit, Remix, Hono and EmDash. Constraints:

- ESM only. Delivery uses the standard `fetch`; no `node:*` modules, no runtime dependencies.
- Configuration is passed in as an object. Reading a TOML file is Node-specific and lives outside the core entry point, if at all.
- Never run it in the browser: notifier URLs and tokens are secrets.

### EmDash notes

- EmDash is not Cloudflare-only. Official templates come in a Cloudflare flavour (Workers, D1, R2) and a Node.js flavour (`@astrojs/node`, SQLite/libSQL/PostgreSQL, local or S3 storage), so it runs on Cloudflare, a VPS, or containers on GCP/AWS. PHP-only shared hosting cannot run it (it needs a resident Node process).
- On Node.js, EmDash runs sandboxed plugins inside workerd as a child process. So `noroshi-emdash` sees a Workers-like environment everywhere, which is why `@noroshi/core` is `fetch`-only.
- `email:beforeSend` / `email:afterSend` are non-exclusive middleware hooks — several plugins can observe mail. noroshi uses these.
- EmDash *system* mail (magic links, invites) skips the observer hooks; only the exclusive `email:deliver` transport sees it. noroshi deliberately does **not** register `email:deliver`, because that would replace the site's real email provider. Consequence: system mail is out of scope for `noroshi-emdash`.

### Astro and static site generators

- Astro has no built-in email sending and no global mail hook. In server (SSR) mode, call `@noroshi/core` from API routes, Actions or middleware wherever you send mail or handle errors.
- Static output (Astro static, Hugo, Jekyll, Eleventy …) has no runtime on the server, so there is nothing to hook. Forms on such sites go through a third-party form service that emails you — point the `noroshi` IMAP watcher at that mailbox instead.

## Scope boundary (avoiding the swamp)

The tempting failure mode is "a noroshi library for every language and framework". That multiplies notifier implementations and their bugs. The rule:

1. Notifier logic exists in exactly three implementations: Rust (watcher), PHP (WordPress), TypeScript (core). They are kept in lockstep by the shared spec in [config.md](config.md) and [notifiers.md](notifiers.md), and by shared test fixtures (planned).
2. Every other environment integrates through one of:
   - email (the IMAP watcher), or
   - the `noroshi send` CLI subcommand (planned), which any language can shell out to.
3. New frameworks get *adapters* (thin glue to an existing implementation), never new notifier code.
4. The Rust implementation is also published as a library crate, so Rust web frameworks (actix-web, axum, …) use it directly.

### Rejected: a C ABI shared library

Shipping the Rust implementation as a `.so`/`.dll`/`.dylib` for every language's FFI was considered and rejected:

- It does not reach the environments that matter most here: browsers (secrets would leak), Cloudflare Workers / workerd (no native code), edge/serverless functions (native modules often unsupported), and PHP on shared hosting (FFI usually disabled).
- It trades one small piece of logic (an HTTP POST of JSON) for per-OS/arch builds, per-ecosystem native packaging (gem, npm, composer, PyPI) and ABI stability work.
- What actually needs to be shared is the behaviour, which the spec and shared fixtures already capture.

Static sites (Hugo, Jekyll, Astro static output) have no server-side runtime at all, so no library of any kind applies; they use the IMAP watcher.

## Watcher (`noroshi`) technical choices

| Concern | Choice | Reason |
|---|---|---|
| Language | Rust | Small resident memory, single static binary, no runtime to install. |
| Async runtime | `tokio` | De facto standard; required by the IMAP and HTTP crates below. |
| IMAP | `async-imap` | Supports IDLE. |
| TLS | `rustls` (no OpenSSL) | Enables fully static musl builds; no system library dependency. |
| HTTP | `reqwest` with `rustls` | Webhook delivery. |
| Config | `serde` + `toml` | Matches the shared spec. |
| Distribution | `dist` (formerly cargo-dist) on GitHub Actions | Builds Linux x86_64/aarch64 (static musl), macOS, Windows; publishes GitHub Releases, installer scripts, optional Homebrew. |
| Container | `scratch`/distroless image with the static binary | No shell or libc needed. |

### Watcher behaviour (planned)

- One task per configured mailbox. Connect, `SELECT` the folder, process unseen messages newer than the last processed UID, then `IDLE`.
- Re-issue `IDLE` before the server's timeout (RFC 2177 recommends re-issuing at least every 29 minutes); reconnect with backoff on any error.
- Track the last processed UID (and UIDVALIDITY) per mailbox in a small state file so restarts neither drop nor duplicate alerts.
- Do not modify the mailbox by default (no flags, no moves). Optional: mark as seen / move to a folder after forwarding.
- Authentication: password / app password first; OAuth2 (XOAUTH2) for Gmail and Microsoft 365 later.

## Message shape sent to notifiers

Each forwarded mail becomes one notification with:

- **title:** the email subject
- **body:** the plain-text part (HTML converted to text if that is all there is), truncated to the notifier's limit
- **meta:** from, to, date, and the name of the matching rule

Exact per-notifier payloads are in [notifiers.md](notifiers.md).
