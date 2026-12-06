=== noroshi ===
Contributors: otaqq
Tags: notifications, slack, discord, email, alerts
Requires at least: 6.4
Tested up to: 7.1
Requires PHP: 7.4
Stable tag: 0.1.0
License: GPL-2.0-or-later
License URI: https://www.gnu.org/licenses/gpl-2.0.html

Forwards alert emails sent by WordPress to Slack, Discord or a webhook.

== Description ==

Security plugins, backups and updates tell you about problems by email, and email is where alerts go to be ignored. noroshi watches the mail WordPress sends and forwards the messages that match your rules to the chat apps you actually look at.

* Rules match on From, To and Subject (substring or regular expression).
* Notifiers: Slack, Discord, and a generic webhook.
* The mail itself is still sent as usual.
* Nothing is forwarded until you add a notifier and a rule.

== External services ==

noroshi sends notifications only to the services you configure, and only for mail that matches one of your rules. Each notification contains the mail's subject, body, From and To addresses, the time and the name of the rule. Nothing else is sent, and nothing is sent anywhere else.

* Slack, through the incoming webhook URL you enter. [Terms of service](https://slack.com/terms-of-service), [privacy policy](https://slack.com/trust/privacy/privacy-policy).
* Discord, through the channel webhook URL you enter. [Terms of service](https://discord.com/terms), [privacy policy](https://discord.com/privacy).
* A webhook: any URL you enter, run by you or by a service you choose.

== Changelog ==

= 0.1.0 =
* First release.
