1. Install `noroshi` from the plugin registry in your EmDash admin. It asks for two permissions: to observe the mail the site sends, and to make requests to `hooks.slack.com`, `discord.com` and `discordapp.com`.
2. Open the plugin's page, **noroshi**, in the admin.
3. Enter the webhook URLs, one per line: a Slack incoming webhook (`https://hooks.slack.com/services/…`) or a Discord channel webhook (`https://discord.com/api/webhooks/…`). See the FAQ for how to make them.
4. Under **Subject contains**, enter words, one per line, case-insensitive. Mail whose subject contains any of them is forwarded to every URL. Leave it empty to forward all mail.
5. **Save**, then **Send test** to check each URL.
