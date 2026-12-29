# Notifiers

How each notifier type is addressed and what is sent. Limits were checked against the vendors' docs in December 2026.

`slack` and `discord` are tried against the real services, and `webhook` against a local receiver. `teams`, `google-chat` and `telegram` are built from the vendors' docs and covered by payload unit tests only, not yet sent to the real services; see [roadmap.md](roadmap.md).

| `type` | Mechanism | Needs | What is sent | Limits applied |
|---|---|---|---|---|
| `slack` | Incoming Webhook, `POST` JSON | `url` | Block Kit: `header` (subject, `plain_text`), `rich_text` (body: one `rich_text_section` with one `text` element), `context` (from, to, date, rule, mailbox, `plain_text`). The body is `rich_text` because Slack's clients fold the line breaks of a `section`'s `plain_text`; a `text` element keeps them, and shows markup and mentions as typed. Top-level `text` is the subject, escaped (`&`, `<`, `>`), as the notification fallback. | header 150, body 3000, context 2000. Slack rejects the whole message (`invalid_blocks`) instead of truncating, so noroshi cuts first. |
| `discord` | Channel webhook, `POST` JSON | `url` | One embed: title = subject, description = body, fields From / To / Rule / Mailbox, `timestamp` = date. `allowed_mentions: {"parse": []}` so `@everyone` or `<@id>` in a mail never pings anyone. | title 256, field 1024, description 4096 and at most what keeps the embed under the 6000 total. |
| `teams` | Workflows (Power Automate) webhook, `POST` JSON | `url` | `{"type": "message", "attachments": [Adaptive Card 1.4]}`: a bold `TextBlock` (subject), a `FactSet` (meta), a `TextBlock` (body). Legacy Office 365 connectors are retired; use the Workflows "post to a channel when a webhook request is received" template. | title 1000, body 20000 (Teams messages are limited to about 28 KB). |
| `google-chat` | Space webhook, `POST` JSON | `url` | `{"text": …}`: subject, one `Label: value` line per meta field, blank line, body. | 4096 |
| `telegram` | Bot API `sendMessage` | `token`, `chat_id` | Same text as Google Chat, no `parse_mode` (plain text, nothing to escape), link previews off. | 4096 |
| `webhook` | `POST` JSON to any URL | `url`, optional `headers` | The generic payload below, untruncated. For services not listed here and for custom receivers. | none |

Lengths are counted in UTF-16 code units, which is never less than the vendors' character counts; a cut text ends with `…`. An empty subject is sent as `(no subject)`. The exact bodies for sample notifications, including cut ones, are in `fixtures/payloads/`.

## Getting a webhook URL

A webhook URL is a secret: anyone who has it can post to the channel. Keep it out of shared files (the watcher reads it from the environment, see [config.md](config.md)).

**Slack** ([Slack's guide](https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks/)):

1. At <https://api.slack.com/apps>, Create New App → From scratch, name it (for example "noroshi") and pick the workspace.
2. Incoming Webhooks: turn on Activate Incoming Webhooks, then Add New Webhook, pick the channel and allow.
3. Copy the URL, `https://hooks.slack.com/services/…`.

**Discord** ([Discord's guide](https://support.discord.com/hc/en-us/articles/228383668-Intro-to-Webhooks)); needs the Manage Webhooks permission:

1. Server Settings → Integrations → Webhooks → New Webhook.
2. Pick the channel (and a name and avatar, if you like).
3. Copy Webhook URL, `https://discord.com/api/webhooks/…`.

**Any other service**: a URL that accepts a JSON `POST`; the body is the [generic webhook payload](#generic-webhook-payload).

## Delivery

- One HTTP `POST` per notifier, 10 s timeout. Any 2xx is success.
- Retries: 408, 429, 5xx and connection/TLS/timeout errors are retried after 1 s, 5 s and 25 s. `Retry-After` (seconds) is honoured up to 60 s. Other 4xx are not retried, since the payload or URL is wrong and retrying will not help.
- Error messages keep the status and up to 300 characters of the response body, and never the URL: for most chat webhooks the URL is the secret, and for Telegram it contains the bot token.
- The WordPress plugin makes one attempt with a 5 s timeout and retries from WP-Cron instead (see design.md, "WordPress notes"); which failures are retried, and the error messages, are the same.
- `@noroshi/core`'s `send()` also makes one attempt with a 5 s timeout and reports `retryable` and `retryAfter`, leaving retries to the caller; `noroshi-emdash` does not retry.
- The `noroshi-core` crate delivers as above; the application can pass other retry delays, or none.
- TLS uses rustls with the Mozilla root certificates compiled in (`webpki-roots`), so no CA bundle is needed on the host or in the image.

## Generic webhook payload

```json
{
  "source": "noroshi",
  "rule": "wordfence",
  "mailbox": "alerts",
  "title": "[Wordfence Alert] example.com Admin login",
  "body": "plain text body…",
  "from": "wordpress@example.com",
  "to": ["alerts@example.com"],
  "date": "2026-11-04T05:36:17+09:00"
}
```

`mailbox` is absent when the source is a plugin or a direct `notify()` call. `date` is RFC 3339 with the offset of the mail's `Date` header (`Z` for UTC) and absent when the mail has no valid `Date`.

## Candidates for later

| Service | Effort | Note |
|---|---|---|
| Mattermost | trivial | Slack-compatible incoming webhook. |
| Rocket.Chat | low | Incoming webhook. |
| ntfy | low | `POST` to topic URL. |
| Chatwork | low | REST API with token + room ID. |
| LINE WORKS | medium | Bot API with JWT auth. |
| Matrix | medium | Client-Server API with access token. |
| LINE | medium | LINE Notify has ended; needs Messaging API (channel token + user/group ID). |
| Pushover | low | |
