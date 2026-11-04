# Configuration spec

This is the single configuration model shared by every noroshi component. The watcher reads it from a TOML file; `noroshi-wp` and `noroshi-emdash` store the same fields in their settings screens; `@noroshi/core` accepts the same structure as a JavaScript object.

> **Status:** draft. Field names are the contract between components — change them here first, then in every implementation.

## Example (watcher, TOML)

```toml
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
name    = "everything-else"
notify  = []          # explicit drop
```

## `mailbox` (watcher only)

| Field | Type | Required | Default | Notes |
|---|---|---|---|---|
| `name` | string | yes | | Unique; appears in logs and in notification meta. |
| `host` | string | yes | | IMAP server. |
| `port` | integer | no | `993` | Implicit TLS. STARTTLS is not planned. |
| `username` | string | yes | | |
| `password` / `password_env` | string | one of | | Prefer `password_env`. |
| `folder` | string | no | `"INBOX"` | |
| `mark_seen` | bool | no | `false` | Set `\Seen` after forwarding. |
| `move_to` | string | no | | Move to this folder after forwarding. |

## `notifier`

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | string | yes | Referenced from `rule.notify`. |
| `type` | string | yes | `slack`, `discord`, `teams`, `google-chat`, `telegram`, `webhook`. |
| `url` / `url_env` | string | for webhook-based types | |
| `token` / `token_env` | string | `telegram` | Bot token. |
| `chat_id` | string | `telegram` | |
| `headers` | table | no | `webhook` only: extra HTTP headers. |

Per-type details: [notifiers.md](notifiers.md).

Every secret-bearing field `X` also accepts `X_env`, naming an environment variable to read it from. Plugins store secrets in their own settings storage instead.

## `rule`

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | string | yes | |
| `mailbox` | string | no | Watcher only: restrict to one mailbox. |
| `from` | string | no | Case-insensitive substring match on the From address. |
| `to` | string | no | Substring match on any To/Cc address. |
| `subject` | string | no | Case-insensitive substring match. |
| `subject_regex` | string | no | Regex match; wins over `subject` if both set. |
| `notify` | array of string | yes | Notifier names. Empty array = drop the message. |
| `continue` | bool | no | Default `false`. If `true`, keep evaluating later rules after a match. |

Matching: all specified conditions must match (AND). A rule with no conditions matches everything. If no rule matches, the message is dropped.

## Open questions

- Should there be a global default rule instead of "no match = drop"?
- Body matching (`body` / `body_regex`)? Useful, but makes HTML mail handling part of the contract.
- Rate limiting per rule (for alert storms).
