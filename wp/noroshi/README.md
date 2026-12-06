# noroshi-wp

The WordPress plugin of noroshi: forwards the alert emails WordPress sends (through `wp_mail`) to Slack, Discord or a webhook. Design notes: [../../docs/design.md](../../docs/design.md) ("WordPress notes").

## Install

1. Download `noroshi-wp-vX.Y.Z.zip` from the [GitHub Releases](https://github.com/otaqq/noroshi/releases) (tags `wp-v*`).
2. In WordPress: Plugins → Add New Plugin → Upload Plugin, choose the zip, then activate.
3. Settings → noroshi: paste the webhook URLs, optionally the subject words, save, and press the test button.

`readme.txt` is the plugin directory's readme; development commands are in [../../docs/development.md](../../docs/development.md).

## License

GPL-2.0-or-later. See [LICENSE](LICENSE).

This directory is licensed differently from the rest of the repository (Apache-2.0) because a WordPress plugin is combined with WordPress itself (GPL-2.0-or-later), and the WordPress.org plugin directory requires GPL-compatible code.
