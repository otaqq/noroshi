1. Install `noroshi` from the plugin registry in your EmDash admin. It asks for two permissions: to observe the mail the site sends, and to make requests to `hooks.slack.com`, `discord.com` and `discordapp.com`.
2. Open the plugin's page, **noroshi**, in the admin.
3. Under **Webhook 1**, enter a name of your choice and the webhook URL: a Slack incoming webhook (`https://hooks.slack.com/services/…`) or a Discord channel webhook (`https://discord.com/api/webhooks/…`). See the FAQ for how to make them.
4. Under **Rule 1**, enter what the subject must contain, one text per line, case-insensitive; one of them is enough. Leave it empty for all mail. Switch on the webhooks to send it to. Mail that matches several rules goes to the webhooks of all of them.
5. **+ Add webhook** and **+ Add rule** add more, and **− Remove** takes one away. Everything takes effect with **Save**.
6. **Send test** to check each webhook.
