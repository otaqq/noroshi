# Design

## Problem

Many tools only know how to alert by email: WordPress security plugins (Wordfence and friends), cron, backup jobs, hosting control panels, monitoring on shared hosting where nothing else can be installed. Those emails land in an inbox next to newsletters and are noticed hours later, if at all.

noroshi relays such emails to a chat app quickly, with filtering so that only alerts — not every message — are forwarded.

## Goals

- **Fast:** an alert reaches chat within seconds of being sent or received (IMAP IDLE, not polling, where the server supports it).
- **Small and boring to run:** the mailbox watcher is a single static binary with a small, steady memory footprint, suitable for a tiny VPS, a NAS, or a container.
- **No database:** everything is configured in one file; the only thing the watcher writes is a small state file per mailbox.
- **Leaves the mailbox as it is:** the watcher never marks messages as read. Deleting is opt-in per rule.
- **One configuration model** across every component, so that docs, examples and mental models carry over.
- **Major chat apps out of the box,** plus a generic webhook for everything else.
- **No message content leaves except to the configured notifiers.** No telemetry.

## Non-goals

- Not a mail server, not an MTA, not a mailing-list manager.
- Not a two-way bridge: chat replies are not turned back into email.
- No database and no config editing in the web UI.
- Not a general notification hub with retries queues, escalation policies and on-call schedules. Use a real incident tool for that; noroshi can feed it via webhook.
- No per-language ports of the library beyond PHP (WordPress) and TypeScript (EmDash / Astro / Node). Anything else uses the watcher or the generic CLI path — see *Scope boundary* below.

## Components

| Component | Where it catches mail | Why it exists |
|---|---|---|
| `noroshi` (Rust) | Any mailbox via IMAP IDLE | The universal path. Works with anything that can send email, including systems you cannot modify. |
| `noroshi-core` (Rust) | — | The delivery part of the watcher as a crate of its own, for Rust applications that send notifications without mail. |
| `noroshi-wp` (PHP) | WordPress `wp_mail` | Shared hosting usually cannot run a daemon; a plugin can. Also the fastest path: no mailbox round trip. |
| `@noroshi/core` (TS) | — | Notifier and rule implementation for JavaScript runtimes. Frameworks without a mail hook (Astro, plain Node) call `notify()` directly. |
| `noroshi-emdash` (TS) | EmDash `email:afterSend` | Thin adapter from EmDash's email hooks to `@noroshi/core`. |

### WordPress notes (`noroshi-wp`)

- **Catching mail:** the `wp_mail` filter, which sees the arguments (`to`, `subject`, `message`, `headers`) before sending and returns them unchanged, so sending is never affected. Plugins that replace `wp_mail()` for SMTP or an API usually still apply this filter. The filter runs last (priority `PHP_INT_MAX`), so changes by other plugins are seen. From is the `From:` header, or WordPress's default (`wordpress@` and the site's host without `www.`), passed through the `wp_mail_from` filter as `wp_mail()` does; To is `to` plus `Cc:` headers. The content type is the `Content-Type:` header or `text/plain`, passed through `wp_mail_content_type`; an HTML message is converted to text (head, style and script dropped, block elements on their own lines, entities decoded), as the watcher does. `date` is the time `wp_mail` was called, in the site's timezone (RFC 3339). Each notifier gets the name of the first matching rule that lists it. Settings are the option `noroshi_settings`, with the `notifier` and `rule` tables of config.md.
- **Sending:** not inside the request. Matched mail is collected and sent on `shutdown` (priority `PHP_INT_MAX`), after `fastcgi_finish_request()` (PHP-FPM) or `litespeed_finish_request()` (LiteSpeed) where available, so the visitor does not wait. One attempt per notifier with a 5 s timeout, through the WordPress HTTP API (`wp_safe_remote_post`, so the site's proxy settings apply and private or loopback addresses are refused, except the site's own host; a webhook on a private network needs the core filter `http_request_host_is_external` to return true for its host).
- **Retries:** a notification that failed with an error that may pass (connection error or timeout, 408, 429, 5xx; as in [notifiers.md](notifiers.md)) goes to a queue in the option `noroshi_retry_queue` (not autoloaded; at most 50 entries, the oldest is dropped), and WP-Cron (hook `noroshi_retry`, one event for the earliest entry) sends it again after 1, 5 and 25 minutes, then gives up. Other failures are not queued. `Retry-After` is not looked at, since the watcher honours it only up to 60 s, shorter than the first delay. Entries of a notifier removed from the settings are dropped. A notifier's name is its type and the first 12 hex digits of the SHA-256 of its URL, so a queued entry can never be sent to another URL after the URLs are reordered or removed (names were positional before 0.1.2). WP-Cron runs on page visits, so on a quiet site a retry can come later; a real cron calling `wp-cron.php` fixes that.
- **Settings:** Settings → noroshi has the two lists of [config.md](config.md), like the EmDash page. **Webhooks**: a name and a URL (Slack and Discord are recognised by their URL, `hooks.slack.com` and `discord.com/api/webhooks/`; any other URL gets the `webhook` body). **Rules**: texts of which the subject must contain one, one per line (empty: all mail), and a checkbox for every webhook to send to. + and − buttons add and remove rows, with a few lines of inline JavaScript that copy a `<template>` and keep the rules' checkboxes in step with the webhooks on the page; nothing is stored until Save. The lists are stored in the option `noroshi_settings` as the `notifier` and `rule` tables of config.md, one rule per text; neighbouring rules with the same webhooks are shown as one. Every rule has `continue = true`, since a mail that matches two rules has to reach the webhooks of both and the first match would otherwise end the search. The name on the page is stored as `label` beside the notifier's `name`, which stays the hash of the URL for the retry queue's sake; without a name the webhook's type is used, and equal names get a number. Settings of 0.1.x, which have no labels and notify every URL in every rule, show and behave as before. The same URL entered twice is kept once. A rule whose webhooks are all gone is kept and named in a message, since it sends nothing. There is no From condition, because WordPress sends most mail from the same address. A test button sends a test notification to every URL and shows the result of each. Only users with `manage_options` see the page; on multisite each site has its own settings. There is no history or resend: the plugin only forwards mail as WordPress sends it, and failures that may pass are retried automatically.
- **Notifiers:** `slack`, `discord` and `webhook` in v0.1, with the payloads and limits of [notifiers.md](notifiers.md). The others follow once they are tried against the real services.
- **Nothing is sent until an administrator adds a rule and a notifier**, so mail content leaves the site only to services the administrator chose. No telemetry.
- **Translations:** none bundled, and no `load_plugin_textdomain()`. WordPress.org loads them from translate.wordpress.org by the text domain `noroshi` (the directory's reviewers ask for this). The Japanese ones are kept in `translations/`, checked against the code and `readme.txt` by a test, and imported there by hand after a release (development.md).
- **Requirements:** PHP 7.4 or later, WordPress 6.4 or later. No bundled libraries; Composer is for development tools only. Case-insensitive matching of non-ASCII text needs the `mbstring` extension (present on nearly every host); without it only ASCII letters are folded.
- **Distribution:** the WordPress.org plugin directory (<https://wordpress.org/plugins/noroshi/>, from 0.1.2) and GitHub Releases (the same zip, and pre-releases). The code follows the WordPress.org plugin guidelines (GPL, prefixed names, sanitized input, escaped output, nonces and capability checks, the external services described in `readme.txt`).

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
- `noroshi-emdash` is a sandboxed plugin. It declares `hooks.email-events:register` and `network:request`, with `allowedHosts` limited to `hooks.slack.com`, `discord.com` and `discordapp.com`; so it takes Slack and Discord webhooks only, not the generic `webhook` type, which would need `network:request:unrestricted` and a heavier consent prompt at install.
- Its settings page is Block Kit returned by the plugin's `admin` route (`plugins:manage`): the same two lists as `noroshi-wp`, webhooks and rules, stored with `ctx.settings` as `notifier` and `rule` lists exactly like `noroshi-wp` builds them, plus a test button. URLs that are not Slack or Discord webhooks are left out with a message. Both lists are in one form with one Save: Block Kit's `repeater` field is for the content editor and renders nothing on a plugin page. **+ Add webhook**, **+ Add rule** and **− Remove …** are buttons in the form that only change the page; nothing is stored until Save. Pressing one does not send what was typed, but the admin keeps it for as long as the form's `block_id` stays the same, so the answer reuses the id. The buttons carry the page's state (form id, number of rows and removed rows of each list) as their value, because the plugin keeps none. The admin also keeps sending the values of removed rows, so Save's `action_id` names the rows to leave out. After Save the form gets a new id, which drops the old values. The webhooks of a rule are one toggle each and not a checkbox group, because the admin sets a checkbox group back to its saved values whenever the page is drawn again (`@emdash-cms/blocks` 1.7.1).
- `email:afterSend` runs after the mail is sent, and EmDash stops it at 5 s. The plugin sends to every notifier at the same time with a 4 s timeout, and makes one attempt: a failure is logged (`ctx.log`), not retried. The mail's `From` is not in the hook's event, so notifications have no From.

### Astro and static site generators

- Astro has no built-in email sending and no global mail hook. In server (SSR) mode, call `@noroshi/core` from API routes, Actions or middleware wherever you send mail or handle errors.
- Static output (Astro static, Hugo, Jekyll, Eleventy …) has no runtime on the server, so there is nothing to hook. Forms on such sites go through a third-party form service that emails you — point the `noroshi` IMAP watcher at that mailbox instead.

## Scope boundary (avoiding the swamp)

The tempting failure mode is "a noroshi library for every language and framework". That multiplies notifier implementations and their bugs. The rule:

1. Notifier logic exists in exactly three implementations: Rust (`noroshi-core`, used by the watcher), PHP (WordPress), TypeScript (core). They are kept in lockstep by the shared spec in [config.md](config.md) and [notifiers.md](notifiers.md), and by shared test fixtures in `fixtures/`: rule matching (`rules/`), mail decoding (`mail/`, watcher only) and notifier payloads (`payloads/`, added with `noroshi-wp`).
2. Every other environment integrates through one of:
   - email (the IMAP watcher), or
   - the `noroshi send` CLI subcommand, which any language can shell out to.
3. New frameworks get *adapters* (thin glue to an existing implementation), never new notifier code.
4. Rust applications (actix-web, axum, …) use the Rust implementation directly, through the `noroshi-core` crate.

### `noroshi-core` notes

- **What it holds:** the payloads, the text limits and escaping, delivery with retries, and the TLS configuration. Rules, history, queues and the configuration file stay in the watcher or the application. It does not depend on the IMAP, mail parsing, web or command line crates.
- **Checked targets:** `Target::slack(url)` and the other constructors refuse an empty URL, one that cannot be parsed, and one that is not `http(s)://`, so an application can reject it before saving it. The watcher builds the variants directly and still checks only that the URL is not empty: a stricter `noroshi check` would refuse configurations that load today.
- **Failures:** `SendError` gives `is_retryable()`, `status()` and `retry_after()`. An application with its own queue passes a `RetryPolicy` with no delays and gets the result of the single attempt. No error contains the URL.
- **Nothing process-wide:** it installs no rustls provider and no tracing subscriber, and reads no environment variables or files itself. The one exception is reqwest's own handling of the proxy variables (`HTTPS_PROXY` and so on), as in the watcher.
- **`User-Agent`:** `noroshi-core/X.Y.Z`, or the application's own through `Sender::with_user_agent`; the watcher sends `noroshi/X.Y.Z`.
- **Room to grow:** `Notification`, `Target` and `SendError` are `#[non_exhaustive]`, so a new field or variant does not break applications.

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
| TLS | `rustls` with the `ring` provider (no OpenSSL, no aws-lc) | Enables fully static musl builds without a C toolchain for crypto; no system library dependency. Roots from `webpki-roots`. |
| HTTP | `reqwest` with `rustls` | Webhook delivery. |
| Config | `serde` + `toml` | Matches the shared spec. |
| Distribution | GitHub Actions: static musl binaries for Linux x86_64/aarch64 built in the image's Alpine stage on native runners | The archives and the multi-arch image hold the same binaries. The watcher runs on servers, so Linux only; other platforms build from source. |
| Container | `scratch` image with the static binary | No shell or libc needed. CA roots come from `webpki-roots`, so the image needs no certificate bundle. |
| Mail parsing | `mail-parser` with `full_encoding` | MIME, encoded-words and legacy charsets such as ISO-2022-JP and Shift_JIS; never fails on malformed input. |
| Web UI | `axum`, assets embedded in the binary | No separate frontend build to deploy. |

### Watcher behaviour

- One task per configured mailbox. Connect, `SELECT` the folder, process messages newer than the last processed UID, then `IDLE`.
- Re-issue `IDLE` every 5 minutes. RFC 2177 allows up to 29, but NAT gateways drop idle TCP connections sooner (AWS NAT Gateway after 350 s), and a silently dropped connection is only noticed when IDLE is re-issued. Nothing is lost while a connection is dead, only delayed: the next session fetches from the last processed UID.
- New mail can be announced between the fetch and the start of IDLE; such an `EXISTS` is checked right after IDLE starts, and the wait is skipped.
- Servers without IDLE are polled every 60 s, or every `poll_seconds` of the mailbox. The time between two IDLEs is not configurable: 5 minutes follows from the NAT timeouts above, not from how urgent the mail is.
- Reconnect after any error with backoff from 1 s, doubling to 5 minutes; the backoff resets after a successful `SELECT`. Connecting and each command time out after 60 s.
- New UIDs are listed first (`UID SEARCH UID n:*`) and fetched one at a time, at most the first 1 MiB of each message, so a backlog after downtime is never read into memory at once.
- Track the last processed UID and UIDVALIDITY per mailbox in a small state file so restarts neither drop nor duplicate alerts. "Unseen" cannot be used for this, because the watcher does not set `\Seen` and people read the same mailbox with their own clients.
- No state yet (first start, state file lost) or UIDVALIDITY changed: start from the current `UIDNEXT`, i.e. only mail that arrives from now on. Old unread mail is not replayed, so a first start does not flood the chat.
- Never set `\Seen`: fetch with `BODY.PEEK[]`. The only modification is a rule's `delete` action (see [config.md](config.md)), done after all of the rule's notifiers have succeeded.
- Notifier failure: retry a few times with backoff, then give up on that notification, log it at error level and show it as failed in the web UI. The UID still advances, so one broken notifier does not block the mailbox; the web UI's resend button is the way to deliver it later.
- Decode headers and bodies to UTF-8, including ISO-2022-JP, Shift_JIS and EUC-JP (`mail-parser` with `full_encoding`). The body is the text part; an HTML-only mail is converted to text; attachments are ignored. Shared fixtures in `fixtures/mail/` (`.eml` plus the expected fields as JSON) include Japanese mail in both legacy charsets.
- Authentication: password / app password. Gmail works with an app password. OAuth2 (XOAUTH2) is later; until then Microsoft 365, which has turned off basic authentication for IMAP, is not supported.
- The notifiers chosen for one message are called concurrently, each with the name of the first matching rule that listed it, so one slow or retrying notifier does not hold up the others.
- `SIGTERM` or Ctrl-C stops the watcher at once. A message being handled at that moment may be notified again after the restart (at least once, never lost).

### Command line

```
noroshi [-c FILE] run
noroshi [-c FILE] check [--no-connect]
noroshi [-c FILE] send --title TEXT [--body TEXT|-] [--from ADDR] [--to ADDR]... [--notifier NAME]...
noroshi [-c FILE] healthcheck
```

| Command | What it does |
|---|---|
| `run` | Watches every `[[mailbox]]` (one task each) until `SIGTERM` / Ctrl-C; `SIGHUP` or a change of the file reloads it (see *Deployment*). Needs at least one mailbox. With `[web]`, also serves the web UI; an address that cannot be bound stops it with status 1. |
| `check` | Validates the file, checks that the state directory is writable, and logs in to every mailbox read-only (`EXAMINE`; nothing is fetched or flagged). Reports IDLE support and every rule whose `delete` the server cannot carry out (see [config.md](config.md)). Notifiers are not contacted, because that would post a message. `--no-connect` stops after the file. |
| `send` | Sends one notification. Without `--notifier`, the rules decide as for mail (`--title` is matched as the subject; rules with `mailbox` never match). With `--notifier`, it goes to those notifiers directly. `--body -` reads the body from standard input. This is the integration path for environments without a library (see *Scope boundary*), and the way to try a notifier. |
| `healthcheck` | Requests `/healthz` from a running `run` on `[web] listen` (an unspecified address such as `0.0.0.0` through loopback) and exits `0` on status 200, `1` otherwise. For container health checks, as the image has no shell or curl. Needs `[web]`. Reads only `[state]` and `[web]` and resolves no secret, so it also runs from a shell without the service's environment file. |

- The configuration file is `-c` / `--config`, else `NOROSHI_CONFIG`, else `/etc/noroshi/config.toml`. Every `*_env` secret in it must be set (except for `healthcheck`), including mailbox passwords for `send`, so a host that only sends can use a file with just `[[notifier]]` and `[[rule]]`.
- Exit status: `0` success; `1` a notification failed, a check failed, the health check failed, or the watcher stopped unexpectedly; `2` invalid configuration or command line. A message that matches no rule is not an error.
- Logs go to standard error. The level is set with `NOROSHI_LOG` (`error`, `warn`, `info`, `debug`, or a `tracing` filter such as `noroshi=debug`); the default is `info` for `run` and `warn` otherwise. Lines include the mailbox, UID, rule, notifier and subject; secrets and notifier URLs are never logged.

### Web UI

A status page for checking that the watcher works and for recovering from failures. Read-only apart from one action:

- When the configuration in use was loaded, and, when a newer one was refused, why. The text of a line that does not parse is not shown here or in the reload's log entry, only its position, because it may hold a secret; `noroshi check` prints it.
- Per mailbox, in configuration order: account and folder; state (connecting, watching since when, or the error that ended the last session and when it retries); whether it waits with IDLE or polls, and how often; the last time the server answered (the end of an IDLE, a poll, or opening the folder; IDLE is re-issued every 5 minutes, so on a working connection this is never much older); the last processed UID. Times are in UTC with how long ago. The page is plain HTML without scripts and reloads every 30 seconds.
- Recent notifications (in memory, `web.history` entries, newest first, lost on restart): time, mailbox, UID, sender, subject, and per notifier the rule that chose it and whether it was sent or the error. Only mail sent to at least one notifier is listed; mail that matched no rule, or only a rule with `notify = []`, is not.
- **Resend** on a failed notification (`POST /resend/{id}`): in an IMAP session of its own, fetches the message again by UID (after checking UIDVALIDITY) and sends it to the notifiers that failed, then runs the rule's `delete` if all now succeeded. The button returns to the page at once; the resend runs in a task of its own, so closing the page does not cut it short. The entry shows *resending…* until it finishes, then the new result per notifier, or why the message could not be fetched (gone from the folder, UIDVALIDITY changed, mailbox no longer configured). A second click while one runs does nothing.
- `/favicon.svg`: the shared icon (`images/icon.svg`, built into the binary).
- `/healthz` for container health checks: status 200 and `ok` while the process serves requests. It does not depend on the mailboxes, because restarting does not fix an IMAP server that is down; the watcher reconnects by itself.

There is no authentication and no config editing. Cross-site POSTs are refused (by `Sec-Fetch-Site`, else by comparing `Origin` with `Host`), so another web page open in the same browser cannot trigger a resend. Config stays in the file (Kubernetes ConfigMaps and Secrets are read-only anyway); the page listens on `127.0.0.1` by default. Reach it with an SSH tunnel or `kubectl port-forward`, or put it behind an authenticating reverse proxy. The page shows subjects and senders, so do not expose it publicly.

### Deployment

| Target | Shape |
|---|---|
| systemd | [crates/noroshi/deploy/systemd/noroshi.service](../crates/noroshi/deploy/systemd/noroshi.service): `DynamicUser=yes` and `StateDirectory=noroshi` (state in `/var/lib/noroshi`); secrets via `EnvironmentFile=`; sandboxed (no capabilities, `SystemCallFilter=@system-service`, `MemoryDenyWriteExecute=yes`, IPv4/IPv6/Unix sockets only). Exit status 2 (invalid configuration) is not restarted. |
| Docker / Compose | [crates/noroshi/Dockerfile](../crates/noroshi/Dockerfile): a static musl binary in a `scratch` image, running as UID 65532. [crates/noroshi/deploy/compose/](../crates/noroshi/deploy/compose/): the config directory mounted read-only (a directory, so a reload sees an edited file), a named volume for the state dir, secrets from `.env`. The status page listens on `0.0.0.0:7878` in the container and is published on the host's loopback only. Health check: `noroshi healthcheck` (the image has no shell or curl). |
| Kubernetes (Helm) | [crates/noroshi/deploy/helm/](../crates/noroshi/deploy/helm/), published as `oci://ghcr.io/otaqq/charts/noroshi`. Deployment with `replicas: 1` and `strategy: Recreate` — two running watchers would send every alert twice, and a rolling update briefly runs two. A PVC for the state dir; the config file as TOML in the `config` value, put in a ConfigMap with `[state]` and `[web]` added by the chart; secrets from a Secret as environment variables (`envFromSecret`); a checksum annotation so config changes restart the pod. The liveness probe is `exec: noroshi healthcheck`, so the web UI stays on loopback in the pod, reached with `kubectl port-forward`; there is no Service. |

Config reload: `run` re-reads the file a few seconds after it, or a `*_file` secret it names, was changed, and at once on `SIGHUP` (`systemctl reload noroshi`, `docker compose kill -s HUP noroshi`). Changes are found by comparing the content every 2 seconds, not with inotify, which misses changes made on a network file system by another host and is easily lost when a bind mount or a ConfigMap replaces the file. A change is applied when two checks in a row see the same content, so a half-written file is not. There is no setting to turn this off. Rules and notifiers are replaced at once; mail being handled at that moment finishes with the old ones. A mailbox whose settings did not change keeps its connection, a new one starts, a removed one stops, and a changed one (host, user, password, folder…) reconnects; a message it was handling at that moment may be notified again, as its UID was not saved yet. An invalid file is logged, shown on the status page, and the running configuration kept. `[web]` and `[state]` changes, and secrets from the environment (read when the process starts), take effect after a restart. The recent notifications are kept.

## Message shape sent to notifiers

Each forwarded mail becomes one notification with:

- **title:** the email subject
- **body:** the plain-text part (HTML converted to text if that is all there is), truncated to the notifier's limit
- **meta:** from, to, date, and the name of the matching rule

Exact per-notifier payloads are in [notifiers.md](notifiers.md).
