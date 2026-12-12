# noroshi-emdash

Forward the mail your [EmDash](https://emdashcms.com) site sends — form notifications and the like — to Slack and Discord, when its subject contains a word you choose. Part of [noroshi](https://github.com/otaqq/noroshi), built on `@noroshi/core`.

## Use

1. Install `noroshi` from the EmDash plugin registry. It asks for two permissions: to observe the mail the site sends, and to make requests to `hooks.slack.com`, `discord.com` and `discordapp.com`.
2. Open the plugin's page, **noroshi**, in the admin.
3. Enter the webhook URLs, one per line: a Slack [incoming webhook](https://api.slack.com/messaging/webhooks) (`https://hooks.slack.com/services/…`) or a Discord [channel webhook](https://support.discord.com/hc/en-us/articles/228383668) (`https://discord.com/api/webhooks/…`).
4. Under **Subject contains**, enter words, one per line, case-insensitive. Mail whose subject contains any of them is forwarded to every URL. Leave it empty to forward all mail.
5. **Save**, then **Send test** to check each URL.

Limits:

- EmDash's own system mail (magic links, invitations) does not pass through the hook plugins can observe, so it is not forwarded.
- Each mail is forwarded once, right after it is sent; a failed notification is logged, not retried.
- Slack and Discord only. For other services, use the noroshi watcher on a mailbox, or call `@noroshi/core` from your own code.

## Develop

From the repository root, `mise run js-install`, `mise run js-test` and `mise run js-check`. In this directory, `pnpm bundle` builds the registry tarball and `pnpm dev` rebuilds on save for a local site. See [docs/development.md](https://github.com/otaqq/noroshi/blob/main/docs/development.md).

## License

MIT. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) to match EmDash itself, which is MIT.
