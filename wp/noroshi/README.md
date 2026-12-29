# noroshi-wp

The WordPress plugin of noroshi: forwards the alert emails WordPress sends (through `wp_mail`) to Slack, Discord or a webhook. Design notes: [../../docs/design.md](../../docs/design.md) ("WordPress notes").

## Install

1. In WordPress: Plugins → Add New Plugin, search for "noroshi", install and activate it. The plugin's page in the directory: <https://wordpress.org/plugins/noroshi/>.
2. Set it up as below.

The same zip is on the [GitHub Releases](https://github.com/otaqq/noroshi/releases) (tags `wp-v*`; Plugins → Add New Plugin → Upload Plugin), with pre-releases that are not in the directory.

## Use

![Settings → noroshi: two webhooks, and two rules that send to them](.wordpress-org/screenshot-1.png)

1. Open Settings → noroshi.
2. Under **Webhooks**, enter a name of your choice and the webhook URL. How to get one: [../../docs/notifiers.md](../../docs/notifiers.md#getting-a-webhook-url).
3. Under **Rules**, tick the webhooks to send to, and enter what the subject must contain, one text per line, case-insensitive; one of them is enough. Leave it empty for all mail. Mail that matches several rules goes to the webhooks of all of them.
4. **+** adds another webhook or rule, and **−** removes one. Everything takes effect with **Save**.
5. **Send test** checks each webhook.

## Develop

`readme.txt` is the plugin directory's readme; development commands are in [../../docs/development.md](../../docs/development.md).

## License

GPL-2.0-or-later. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) because a WordPress plugin is combined with WordPress itself (GPL-2.0-or-later), and the WordPress.org plugin directory requires GPL-compatible code.
