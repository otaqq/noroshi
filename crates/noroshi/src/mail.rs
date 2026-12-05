//! Decoding a raw message into the fields rules and notifiers use.
//!
//! Headers and bodies are decoded to UTF-8, including legacy Japanese
//! charsets (ISO-2022-JP, Shift_JIS, EUC-JP). Parsing never fails: a damaged
//! message yields whatever could be read.

use mail_parser::MessageParser;

use crate::notify::Notification;
use crate::rules::MailMeta;

/// A decoded message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedMail {
    /// The From address (without the display name); empty when absent.
    pub from: String,
    /// To and Cc addresses.
    pub to: Vec<String>,
    /// The decoded subject; empty when absent.
    pub subject: String,
    /// RFC 3339 date from the Date header, when present and valid.
    pub date: Option<String>,
    /// The text body with LF line endings and no trailing whitespace. HTML-only
    /// messages are converted to text; attachments are ignored.
    pub body: String,
}

impl ParsedMail {
    /// Decodes a raw RFC 5322 message.
    pub fn parse(raw: &[u8]) -> ParsedMail {
        let Some(message) = MessageParser::new().parse(raw) else {
            return ParsedMail::default();
        };

        let from = message
            .from()
            .and_then(|list| list.first())
            .and_then(|m| m.address())
            .unwrap_or_default()
            .to_string();
        let to = [message.to(), message.cc()]
            .into_iter()
            .flatten()
            .flat_map(|list| {
                list.mailboxes()
                    .filter_map(|m| m.address().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .collect();
        let subject = message.subject().unwrap_or_default().trim().to_string();
        let date = message.date().map(|d| d.to_rfc3339());
        let body = message
            .text_bodies()
            .map(|t| t.replace("\r\n", "\n"))
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_string();

        ParsedMail {
            from,
            to,
            subject,
            date,
            body,
        }
    }

    /// The fields rules match on.
    pub fn meta(&self, mailbox: Option<&str>) -> MailMeta {
        MailMeta {
            mailbox: mailbox.map(str::to_string),
            from: self.from.clone(),
            to: self.to.clone(),
            subject: self.subject.clone(),
        }
    }

    /// The notification for one notifier, sent because of `rule`.
    pub fn notification(&self, rule: &str, mailbox: Option<&str>) -> Notification {
        Notification {
            title: self.subject.clone(),
            body: self.body.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            date: self.date.clone(),
            rule: rule.to_string(),
            mailbox: mailbox.map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::path::PathBuf;

    #[derive(Deserialize)]
    struct Expect {
        from: String,
        to: Vec<String>,
        subject: String,
        date: Option<String>,
        body: Option<String>,
        #[serde(default)]
        body_contains: Vec<String>,
        #[serde(default)]
        body_not_contains: Vec<String>,
    }

    /// Runs every `fixtures/mail/<name>.eml` against `<name>.json`.
    #[test]
    fn shared_mail_fixtures() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mail");
        let mut emls: Vec<_> = std::fs::read_dir(&dir)
            .expect("fixtures/mail exists")
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "eml"))
            .collect();
        emls.sort();
        assert!(!emls.is_empty());

        for eml in emls {
            let name = eml.display().to_string();
            let expect: Expect =
                serde_json::from_str(&std::fs::read_to_string(eml.with_extension("json")).unwrap())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            let got = ParsedMail::parse(&std::fs::read(&eml).unwrap());

            assert_eq!(got.from, expect.from, "{name}: from");
            assert_eq!(got.to, expect.to, "{name}: to");
            assert_eq!(got.subject, expect.subject, "{name}: subject");
            assert_eq!(got.date, expect.date, "{name}: date");
            if let Some(body) = &expect.body {
                assert_eq!(&got.body, body, "{name}: body");
            }
            for s in &expect.body_contains {
                assert!(
                    got.body.contains(s.as_str()),
                    "{name}: body lacks {s:?}: {:?}",
                    got.body
                );
            }
            for s in &expect.body_not_contains {
                assert!(
                    !got.body.contains(s.as_str()),
                    "{name}: body has {s:?}: {:?}",
                    got.body
                );
            }
        }
    }

    #[test]
    fn garbage_does_not_panic() {
        let got = ParsedMail::parse(b"\xff\xfe not a mail");
        assert_eq!(got.from, "");
        let _ = ParsedMail::parse(b"");
    }

    #[test]
    fn meta_and_notification_carry_the_fields() {
        let mail = ParsedMail {
            from: "a@example.com".into(),
            to: vec!["b@example.com".into()],
            subject: "s".into(),
            date: None,
            body: "b".into(),
        };
        let meta = mail.meta(Some("alerts"));
        assert_eq!(meta.mailbox.as_deref(), Some("alerts"));
        assert_eq!(meta.subject, "s");
        let n = mail.notification("r", Some("alerts"));
        assert_eq!((n.title.as_str(), n.rule.as_str()), ("s", "r"));
        assert_eq!(n.mailbox.as_deref(), Some("alerts"));
    }
}
