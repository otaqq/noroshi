Forms and other parts of your site tell you about things by email, and email is where alerts go to be ignored. noroshi watches the mail your EmDash site sends and forwards the messages that match your rules to the chat apps you actually look at.

- **noroshi** in the admin: paste webhook URLs, one per line. Slack and Discord are recognised by their URL.
- Choose words the subject must contain (for example "Contact"), or leave it empty to forward all mail.
- **Send test** sends a test notification to every URL.
- The mail itself is still sent as usual.
- Nothing is forwarded until you add a webhook URL.

Limits:

- EmDash's own system mail (magic links, invitations) does not pass through the hook plugins can observe, so it is not forwarded.
- Each mail is forwarded once, right after it is sent; a failed notification is logged, not sent again.
- Slack and Discord only.

## External services

noroshi sends notifications only to the webhook URLs you enter, and only for mail whose subject contains one of your words (or all mail, if you set none). Each notification contains the mail's subject, body, From and To addresses, the time and the matching word. Nothing else is sent, and nothing is sent anywhere else.

- Slack, through the incoming webhook URL you enter. [Terms of service](https://slack.com/terms-of-service), [privacy policy](https://slack.com/trust/privacy/privacy-policy).
- Discord, through the channel webhook URL you enter. [Terms of service](https://discord.com/terms), [privacy policy](https://discord.com/privacy).

Source code, issues, and noroshi for other places (a watcher for any IMAP mailbox, a WordPress plugin): [github.com/otaqq/noroshi](https://github.com/otaqq/noroshi).
