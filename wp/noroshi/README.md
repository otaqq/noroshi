# noroshi-wp

The WordPress plugin of noroshi: forwards the alert emails WordPress sends (through `wp_mail`) to Slack, Discord or a webhook. Design notes: [../../docs/design.md](../../docs/design.md) ("WordPress notes").

## Install

1. In WordPress: Plugins → Add New Plugin, search for "noroshi", install and activate it. The plugin's page in the directory: <https://wordpress.org/plugins/noroshi/>.
2. Settings → noroshi: add a webhook, and a rule with what the subject must contain (one text per line, empty: all mail) and the webhooks to send to; save, and press the test button.

The same zip is on the [GitHub Releases](https://github.com/otaqq/noroshi/releases) (tags `wp-v*`; Plugins → Add New Plugin → Upload Plugin), with pre-releases that are not in the directory.

`readme.txt` is the plugin directory's readme; development commands are in [../../docs/development.md](../../docs/development.md).

## License

GPL-2.0-or-later. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) because a WordPress plugin is combined with WordPress itself (GPL-2.0-or-later), and the WordPress.org plugin directory requires GPL-compatible code.
