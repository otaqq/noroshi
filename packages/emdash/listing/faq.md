### How do I get a Slack webhook URL?

At [api.slack.com/apps](https://api.slack.com/apps), create an app ("From scratch") in your workspace. Under Incoming Webhooks, turn them on, add a webhook for the channel, and copy its URL (`https://hooks.slack.com/services/…`). [Slack's guide](https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks/).

### How do I get a Discord webhook URL?

In the server settings, Integrations → Webhooks → New Webhook. Pick the channel and press Copy Webhook URL (`https://discord.com/api/webhooks/…`). You need the Manage Webhooks permission. [Discord's guide](https://support.discord.com/hc/en-us/articles/228383668-Intro-to-Webhooks).

### Can different mail go to different channels?

Yes. Add a webhook for each channel, then a rule for each kind of mail, and switch on the webhooks it goes to. Mail that matches several rules goes to the webhooks of all of them, once each.

### What does a notification look like?

The mail's subject as the title, its body, and the From and To addresses, the time and the matching rule. See the screenshots.

### Where do I report a problem?

On GitHub: [github.com/otaqq/noroshi/issues](https://github.com/otaqq/noroshi/issues).
