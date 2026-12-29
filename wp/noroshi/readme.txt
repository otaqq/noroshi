=== noroshi ===
Contributors: otaqq
Tags: notifications, slack, discord, email, alerts
Requires at least: 6.4
Tested up to: 7.2
Requires PHP: 7.4
Stable tag: 0.2.0
License: GPL-2.0-or-later
License URI: https://www.gnu.org/licenses/gpl-2.0.html

Forwards alert emails sent by WordPress to Slack, Discord or a webhook.

== Description ==

Security plugins, backups and updates tell you about problems by email, and email is where alerts go to be ignored. noroshi watches the mail WordPress sends and forwards the messages that match your rules to the chat apps you actually look at.

* Settings → noroshi: add your webhooks, each with a name. Slack and Discord are recognised by their URL; any other URL receives JSON.
* Add rules: what the subject must contain (for example "Wordfence", or nothing for all mail) and which webhooks to send it to. Security alerts can go to one channel and contact forms to another, or to both.
* A test button sends a test notification to every webhook.
* The mail itself is still sent as usual. A notification that fails for a passing reason is sent again after 1, 5 and 25 minutes.
* Nothing is forwarded until you add a webhook URL.
* English and Japanese.

Source code, issues, and noroshi for other places (a watcher for any IMAP mailbox, an EmDash plugin): [github.com/otaqq/noroshi](https://github.com/otaqq/noroshi).

== Installation ==

1. In Plugins → Add New Plugin, search for "noroshi", install and activate it.
2. Open Settings → noroshi.
3. Under Webhooks, enter a name of your choice and the webhook URL. How to get one for Slack or Discord is in the FAQ.
4. Under Rules, tick the webhooks to send to, and enter what the subject must contain, one text per line. One of them is enough, and upper and lower case are the same. Leave it empty for all mail.
5. The + buttons add another webhook or rule, and − removes one. Everything takes effect with Save.
6. Press Send test to check each webhook.

== Frequently Asked Questions ==

= Can different mail go to different channels? =

Yes. Add a webhook for each channel, then a rule for each kind of mail, and tick the webhooks it goes to. Mail that matches several rules goes to the webhooks of all of them, once each.

= How do I get a Slack webhook URL? =

At https://api.slack.com/apps, create an app ("From scratch") in your workspace. Under Incoming Webhooks, turn them on, add a webhook for the channel, and copy its URL (https://hooks.slack.com/services/…). Slack's guide: https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks/

= How do I get a Discord webhook URL? =

In the server settings, Integrations → Webhooks → New Webhook. Pick the channel and press Copy Webhook URL (https://discord.com/api/webhooks/…). You need the Manage Webhooks permission. Discord's guide: https://support.discord.com/hc/en-us/articles/228383668-Intro-to-Webhooks

= What does a notification look like? =

The mail's subject as the title, its body, and the From and To addresses, the time and the matching rule. See the screenshots. Any other URL receives the same as JSON: https://github.com/otaqq/noroshi/blob/main/docs/notifiers.md

= Where do I report a problem? =

On GitHub: https://github.com/otaqq/noroshi/issues

== External services ==

noroshi sends notifications only to the services you configure, and only for mail that matches a rule you set for them. Each notification contains the mail's subject, body, From and To addresses, the time and the matching rule. Nothing else is sent, and nothing is sent anywhere else.

* Slack, through the incoming webhook URL you enter. [Terms of service](https://slack.com/terms-of-service), [privacy policy](https://slack.com/trust/privacy/privacy-policy).
* Discord, through the channel webhook URL you enter. [Terms of service](https://discord.com/terms), [privacy policy](https://discord.com/privacy).
* A webhook: any URL you enter, run by you or by a service you choose.

== Screenshots ==

1. Settings → noroshi: the webhooks, and the rules that say which mail goes to which of them.
2. A notification in Slack.
3. A notification in Discord.

== Changelog ==

= 0.2.0 =
* Rules choose the webhooks they send to, so security alerts and contact forms can go to different channels, or to both.
* Webhooks have names, and the settings page has buttons to add and remove webhooks and rules.
* Settings of earlier versions keep working as they are.

= 0.1.3 =
* Fix: in Slack, the mail body lost its line breaks and showed as one paragraph. The body is now sent as rich text, which keeps them.
* A FAQ on getting a Slack or Discord webhook URL, screenshots of a notification in Slack and in Discord, and a link to the source on GitHub.

= 0.1.2 =
* Fix: a queued retry could go to another webhook URL after the URLs were reordered or one was removed. Webhooks are now named after their URL.
* Notifications are sent with wp_safe_remote_post(), so private and loopback addresses are refused.
* Translations are no longer bundled; WordPress.org provides them.

= 0.1.1 =
* Tested up to WordPress 7.2.
* Plugin files refuse direct access.

= 0.1.0 =
* First release.
