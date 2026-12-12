# @noroshi/core

Forward mail to Slack, Discord or any webhook, by the same rules as the [noroshi](../../README.md) watcher and WordPress plugin. Call it wherever your server-side code sends or receives mail: Astro API routes and Actions, Node.js servers, Cloudflare Workers, Deno, Bun. It uses only the standard `fetch` and has no dependencies.

Never run it in the browser: webhook URLs are secrets.

## Usage

```ts
import { notify } from "@noroshi/core";

const config = {
  notifier: [
    { name: "slack", type: "slack", url: env.SLACK_WEBHOOK_URL },
    { name: "discord", type: "discord", url: env.DISCORD_WEBHOOK_URL },
  ],
  rule: [
    { name: "contact", subject: "contact form", notify: ["slack"] },
    { name: "errors", subject_regex: "(?i)^\\[(error|fatal)\\]", notify: ["slack", "discord"] },
  ],
};

const result = await notify(config, {
  from: "site@example.com",
  to: ["owner@example.com"],
  subject: "New contact form entry",
  body: "Name: …",
});
// result.sent: [{ notifier: "slack", rule: "contact", result: { ok: true, retryable: false } }]
```

- The configuration is the `notifier` and `rule` part of noroshi's [configuration spec](../../docs/config.md), as an object. `notifier` types here: `slack`, `discord`, `webhook` (with optional `headers`).
- `notify()` throws `ConfigError` (with `issues`) when the configuration is invalid, and never throws for a failed send: each notifier's `result` says `ok`, `error`, `retryable` and `retryAfter`. It sends to the notifiers at the same time, one attempt each with a 5 s timeout; retrying is up to you.
- `options.fetch` replaces the global `fetch`, such as EmDash's `ctx.http.fetch`; `options.timeoutMs` changes the timeout.
- Lower-level pieces: `parseConfig()` (check a configuration and get every problem), `evaluate()` (which rules match), `payload()` (the request body for a type), `send()` (one notifier, once).

## License

MIT. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) so that it can be bundled into MIT-licensed plugins such as noroshi-emdash without extra notices.
