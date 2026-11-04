# Notifiers

How each notifier type is addressed. Payload details are to be confirmed against each vendor's current docs when implementing; this page records the decisions.

| `type` | Mechanism | Needs | Text limit (approx.) | Notes |
|---|---|---|---|---|
| `slack` | Incoming Webhook, `POST` JSON | `url` | ~40k chars per message; keep well under | Use Block Kit with a plain-text fallback. |
| `discord` | Channel webhook, `POST` JSON | `url` | 2000 chars `content`; 4096 in an embed description | Use one embed: title = subject, description = body. |
| `teams` | Workflows (Power Automate) webhook, `POST` JSON | `url` | — | Legacy Office 365 connectors are retired; use the Workflows "post to a channel when a webhook request is received" template. Send an Adaptive Card. |
| `google-chat` | Space webhook, `POST` JSON | `url` | 4096 chars `text` | Simple `text` message first; cards later. |
| `telegram` | Bot API `sendMessage` | `token`, `chat_id` | 4096 chars | Plain text (avoid MarkdownV2 escaping pitfalls). |
| `webhook` | `POST` JSON to any URL | `url`, optional `headers` | none | Payload below. For services not listed here and for custom receivers. |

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

`mailbox` is absent when the source is a plugin or a direct `notify()` call.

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
