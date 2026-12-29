# noroshi-emdash

Forward the mail your [EmDash](https://emdashcms.com) site sends — form notifications and the like — to Slack and Discord, when its subject contains a word you choose. Part of [noroshi](https://github.com/otaqq/noroshi), built on `@noroshi/core`.

## Use

![The settings page: two webhooks, and two rules that send to them](assets/screenshot-1.png)

1. Install `noroshi` from the EmDash plugin registry. It asks for two permissions: to observe the mail the site sends, and to make requests to `hooks.slack.com`, `discord.com` and `discordapp.com`.
2. Open the plugin's page, **noroshi**, in the admin.
3. Under **Webhook 1**, enter a name of your choice and the webhook URL: a Slack incoming webhook (`https://hooks.slack.com/services/…`) or a Discord channel webhook (`https://discord.com/api/webhooks/…`). How to make them: [docs/notifiers.md](../../docs/notifiers.md#getting-a-webhook-url).
4. Under **Rule 1**, enter what the subject must contain, one text per line, case-insensitive; one of them is enough. Leave it empty for all mail. Switch on the webhooks to send it to. Mail that matches several rules goes to the webhooks of all of them.
5. **+ Add webhook** and **+ Add rule** add more, and **− Remove** takes one away. Everything takes effect with **Save**.
6. **Send test** to check each webhook.

Limits:

- EmDash's own system mail (magic links, invitations) does not pass through the hook plugins can observe, so it is not forwarded.
- Each mail is forwarded once, right after it is sent; a failed notification is logged, not retried.
- Slack and Discord only. For other services, use the noroshi watcher on a mailbox, or call `@noroshi/core` from your own code.

## Develop

From the repository root, `mise run js-install`, `mise run js-test` and `mise run js-check`. In this directory, `pnpm bundle` builds the registry tarball and `pnpm dev` rebuilds on save for a local site. See [docs/development.md](https://github.com/otaqq/noroshi/blob/main/docs/development.md).

## License

MIT. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) to match EmDash itself, which is MIT.
