=== noroshi ===
Contributors: otaqq
Tags: notifications, slack, discord, email, alerts
Requires at least: 6.4
Tested up to: 7.2
Requires PHP: 7.4
Stable tag: 0.1.2
License: GPL-2.0-or-later
License URI: https://www.gnu.org/licenses/gpl-2.0.html

Forwards alert emails sent by WordPress to Slack, Discord or a webhook.

== Description ==

Security plugins, backups and updates tell you about problems by email, and email is where alerts go to be ignored. noroshi watches the mail WordPress sends and forwards the messages that match your rules to the chat apps you actually look at.

* Settings → noroshi: paste webhook URLs, one per line. Slack and Discord are recognised by their URL; any other URL receives JSON.
* Choose words the subject must contain (for example "Wordfence"), or leave it empty to forward all mail.
* A test button sends a test notification to every URL.
* The mail itself is still sent as usual. A notification that fails for a passing reason is sent again after 1, 5 and 25 minutes.
* Nothing is forwarded until you add a webhook URL.
* English and Japanese.

== External services ==

noroshi sends notifications only to the services you configure, and only for mail whose subject contains one of your words (or all mail, if you set none). Each notification contains the mail's subject, body, From and To addresses, the time and the matching word. Nothing else is sent, and nothing is sent anywhere else.

* Slack, through the incoming webhook URL you enter. [Terms of service](https://slack.com/terms-of-service), [privacy policy](https://slack.com/trust/privacy/privacy-policy).
* Discord, through the channel webhook URL you enter. [Terms of service](https://discord.com/terms), [privacy policy](https://discord.com/privacy).
* A webhook: any URL you enter, run by you or by a service you choose.

== Screenshots ==

1. Settings → noroshi: the webhook URLs to notify and the words the subject must contain.

== Changelog ==

= 0.1.2 =
* Fix: a queued retry could go to another webhook URL after the URLs were reordered or one was removed. Webhooks are now named after their URL.
* Notifications are sent with wp_safe_remote_post(), so private and loopback addresses are refused.
* Translations are no longer bundled; WordPress.org provides them.

= 0.1.1 =
* Tested up to WordPress 7.2.
* Plugin files refuse direct access.

= 0.1.0 =
* First release.
