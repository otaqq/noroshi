# Configuration spec

This is the single configuration model shared by every noroshi component. The watcher reads it from a TOML file; `noroshi-wp` and `noroshi-emdash` store the same fields in their settings screens; `@noroshi/core` accepts the same structure as a JavaScript object.

> **Status:** draft. Field names are the contract between components — change them here first, then in every implementation.
>
> Unknown fields are errors, so typos are caught at load time. The watcher reports every problem it finds at once.

## Example (watcher, TOML)

```toml
# Watcher only: where the state file lives (default shown).
[state]
dir = "/var/lib/noroshi"

# Watcher only: status page and resend button. Omit the section to disable.
[web]
listen = "127.0.0.1:7878"

# Mailboxes to watch (watcher only; ignored by the plugins).
[[mailbox]]
name     = "alerts"
host     = "imap.gmail.com"
port     = 993                     # TLS only
username = "alerts@example.com"
password_env = "NOROSHI_ALERTS_PASSWORD"   # read the secret from an env var
folder   = "INBOX"

# Where notifications go.
[[notifier]]
name = "ops-slack"
type = "slack"
url_env = "NOROSHI_SLACK_URL"

[[notifier]]
name = "ops-discord"
type = "discord"
url_env = "NOROSHI_DISCORD_URL"

# Which mail goes where. First matching rule wins unless `continue = true`.
[[rule]]
name    = "wordfence"
from    = "wordpress@example.com"
subject = "Wordfence"
notify  = ["ops-slack", "ops-discord"]

[[rule]]
name    = "newsletter"
from    = "news@example.com"
notify  = []          # do not notify...
delete  = "trash"     # ...but move it to the trash

[[rule]]
name    = "everything-else"
notify  = []          # explicit drop
```

## `state` (watcher only)

| Field | Type | Required | Default | Notes |
|---|---|---|---|---|
| `dir` | string | no | `"/var/lib/noroshi"` | One small file per mailbox (last processed UID and UIDVALIDITY). Must be writable and persistent (a volume in Docker, a PVC in Kubernetes); it is created if missing and checked for writability at startup. |

Each file is `<mailbox name>.json`, with characters other than `A-Z a-z 0-9 - _` percent-encoded, containing `{"uid_validity":…,"last_uid":…}`. Files are replaced atomically. Deleting a file makes that mailbox start from new mail again; a corrupt file is logged and treated the same way.

## `web` (watcher only)

| Field | Type | Required | Default | Notes |
|---|---|---|---|---|
| `listen` | string | no | `"127.0.0.1:7878"` | Address of the status page. The page has **no authentication**: keep it on loopback, or put it behind something that authenticates. |
| `history` | integer | no | `200` | Number of recent notifications kept in memory. |

Without a `[web]` section the page is not served. `/healthz` is served on the same listener; `noroshi healthcheck` reads `listen` from this section to reach it; it does not resolve the `*_env` secrets, so it needs no environment file.

## `mailbox` (watcher only)

| Field | Type | Required | Default | Notes |
|---|---|---|---|---|
| `name` | string | yes | | Unique; appears in logs and in notification meta. |
| `host` | string | yes | | IMAP server. |
| `port` | integer | no | `993` | Implicit TLS. STARTTLS is not planned. |
| `username` | string | yes | | |
| `password` / `password_env` / `password_file` | string | one of | | Prefer `password_env` or `password_file`. For Gmail use an app password (requires 2-Step Verification). |
| `folder` | string | no | `"INBOX"` | |
| `poll_seconds` | integer | no | `60` | How often to look for new mail when the server has no IDLE; at least `5`. Servers may limit clients that ask often. Not used with IDLE (Gmail and most others), where the server announces new mail at once; the status page and `noroshi check` show which one applies. |

One `mailbox` entry is one IMAP connection watching one folder. To watch several folders of the same account, add one entry per folder (Gmail allows 15 simultaneous IMAP connections per account).

The watcher never sets `\Seen`: messages are fetched with `BODY.PEEK[]`. The only change it makes to a mailbox is the `delete` action of a rule.

## `notifier`

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | string | yes | Referenced from `rule.notify`. |
| `type` | string | yes | `slack`, `discord`, `teams`, `google-chat`, `telegram`, `webhook`. |
| `url` / `url_env` / `url_file` | string | for webhook-based types | |
| `token` / `token_env` / `token_file` | string | `telegram` | Bot token. |
| `chat_id` | string | `telegram` | |
| `headers` | table | no | `webhook` only: extra HTTP headers. |

Per-type details: [notifiers.md](notifiers.md). `noroshi-wp` and `@noroshi/core` have `slack`, `discord` and `webhook` so far; `noroshi-emdash` offers `slack` and `discord`.

Every secret-bearing field `X` also accepts `X_env`, naming an environment variable to read it from, and in the watcher `X_file`, naming a file that holds it; give exactly one of them. An environment variable that is unset or empty is an error. Plugins store secrets in their own settings storage instead.

### Secrets in files (watcher only)

```toml
[[notifier]]
name = "ops-slack"
type = "slack"
url_file = "slack_url"    # next to config.toml
```

- The file holds only the value. Line breaks at its end are dropped; a file that is missing, unreadable, empty or not UTF-8 is an error, which names the file and never its content.
- A relative path starts from the directory of the configuration file.
- Unlike an environment variable, which is fixed when the process or container starts, the file is read again at every reload, and changing it triggers one (see *Reload*).
- The watcher's user must be able to read it. The container image runs as UID 65532, so a file with mode `600` owned by you is refused with "Permission denied". Either give it to that user (`sudo chown 65532 slack_url`), or make it `644` inside a directory other users of the host cannot enter (`chmod 700` on the directory *above* the mounted one, which the container does not look at).

## Reload (watcher only)

`noroshi run` compares the configuration file and the `*_file` secrets it names with what it last read every 2 seconds, and reloads a few seconds after a change was saved. `SIGHUP` reloads at once. A file that is still being written is left alone until it is the same twice in a row.

A configuration with a mistake is not used: the one before it keeps running, and the error is logged and shown on the status page until a valid one is loaded. `[state]`, `[web]` and `*_env` secrets take effect after a restart only.

## `rule`

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | string | yes | |
| `mailbox` | string or array of string | no | Watcher only: restrict to these mailboxes, by `name`. |
| `from` | string (watcher: or array of string) | no | Case-insensitive substring match on the From address (not the display name), so `"@example.com"` matches a whole domain. |
| `to` | string | no | Case-insensitive substring match on any To/Cc address. |
| `subject` | string (watcher: or array of string) | no | Case-insensitive substring match. |
| `subject_regex` | string | no | Regex match, case-sensitive unless the pattern uses `(?i)`. Wins over `subject` if both set. The watcher uses Rust's `regex`, the WordPress plugin PCRE (in UTF-8 mode, with Unicode `\w`, `\d` and `\b`) and `@noroshi/core` JavaScript's `RegExp` (with the `u` flag; `\w`, `\d` and `\b` are ASCII only there). Keep to what all three accept — classes, groups, alternation, anchors, repetition, and `(?i)`, `(?s)`, `(?m)` only at the very start of the pattern (JavaScript has no inline flags, so core turns those into `RegExp` flags) — and avoid look-around and backreferences, which Rust lacks. |
| `notify` | array of string | yes | Notifier names. Empty array = drop the message. |
| `continue` | bool | no | Default `false`. If `true`, keep evaluating later rules after a match. |
| `delete` | string | no | Watcher only. `"trash"`: move the message to the trash folder. `"expunge"`: delete it permanently. Omitted: leave the message alone. |

Matching: all specified conditions must match (AND). A rule with no conditions matches everything. If no rule matches, the message is dropped. OR between different fields is expressed with several rules that notify the same notifiers. An empty condition (`from = ""`) is rejected, because it would silently match everything. When `continue` lets several rules match, their notifiers are merged without duplicates, in first-seen order.

### Several values (watcher only)

In the watcher, `mailbox`, `from` and `subject` also take an array: the condition matches when any of its values does (OR), and the other conditions of the rule still have to match too (AND).

```toml
[[rule]]
name    = "logins"
mailbox = ["personal", "work"]
from    = ["@bank.example", "@broker.example"]
subject = ["passkey", "sign-in"]
notify  = ["money-slack"]
```

This matches mail in either mailbox, from either sender, whose subject contains either word. An empty array, or an empty string in it, is an error. `noroshi-wp`, `noroshi-emdash` and `@noroshi/core` accept a single string only, so this is tested in the watcher and not in the shared fixtures.

### Fixtures

Shared test fixtures for matching live in `fixtures/rules/` (JSON, same field names); every implementation runs them.

### `delete`

- Runs only after every notifier of the rule has succeeded, so a failed alert is never lost. A rule with `notify = []` deletes right away. Progress is saved before deleting, so if deleting fails the message stays in the mailbox but is not notified again.
- When several matching rules (`continue = true`) set `delete`, `"expunge"` wins over `"trash"`.
- `"trash"` finds the trash folder by its SPECIAL-USE attribute `\Trash` (RFC 6154), because the name is localized (for example `[Gmail]/Trash`, `[Gmail]/ゴミ箱`), and moves the message with `UID MOVE` (RFC 6851). In Gmail, removing a message from `INBOX` only archives it, so `"trash"` is the way to delete there.
- `"trash"` on a server without MOVE falls back to `UID COPY` + `\Deleted` + `UID EXPUNGE`.
- `"expunge"` sets `\Deleted` and runs `UID EXPUNGE` (RFC 4315) on that UID only, so messages another client has marked `\Deleted` are not expunged with it.
- When the server cannot do what is asked (no `\Trash` folder, no UIDPLUS, or it answers NO), the error is logged and the message is left in place; watching goes on. `noroshi check` reports these cases before they happen.

## Open questions

- Should there be a global default rule instead of "no match = drop"?
- Negated conditions (`not_from`, `not_subject`, …)?
- Body matching (`body` / `body_regex`)? Useful, but makes HTML mail handling part of the contract.
- Rate limiting per rule (for alert storms).
