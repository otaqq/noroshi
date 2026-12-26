//! Rule matching: decides which notifiers get a message and whether it is deleted.
//!
//! Pure functions over validated rules; no I/O.

use crate::config::{DeleteAction, Rule, SubjectMatch};

/// The parts of a message that rules look at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailMeta {
    /// The watched mailbox the message came from; `None` outside the watcher.
    pub mailbox: Option<String>,
    /// The From address.
    pub from: String,
    /// All To and Cc addresses.
    pub to: Vec<String>,
    /// The decoded subject.
    pub subject: String,
}

/// The outcome of evaluating the rules for one message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// Names of the rules that matched, in order.
    pub rules: Vec<String>,
    /// Notifier names to deliver to, deduplicated, in first-seen order.
    pub notify: Vec<String>,
    /// What to do with the message once every notifier has succeeded.
    pub delete: Option<DeleteAction>,
}

impl Decision {
    /// True when no notifier is to be called.
    pub fn is_silent(&self) -> bool {
        self.notify.is_empty()
    }
}

impl Rule {
    /// True when every condition the rule sets matches (AND); a condition with
    /// several values matches when any of them does (OR). No conditions: always true.
    pub fn matches(&self, mail: &MailMeta) -> bool {
        if let Some(names) = &self.mailbox
            && !mail.mailbox.as_ref().is_some_and(|m| names.contains(m))
        {
            return false;
        }
        if let Some(needles) = &self.from
            && !contains_any(&mail.from, needles)
        {
            return false;
        }
        if let Some(needle) = &self.to
            && !mail
                .to
                .iter()
                .any(|addr| addr.to_lowercase().contains(needle.as_str()))
        {
            return false;
        }
        match &self.subject {
            Some(SubjectMatch::Contains(needles)) => contains_any(&mail.subject, needles),
            Some(SubjectMatch::Regex(re)) => re.is_match(&mail.subject),
            None => true,
        }
    }
}

/// Case-insensitive substring match against any of the lowercased needles.
fn contains_any(text: &str, needles: &[String]) -> bool {
    let text = text.to_lowercase();
    needles.iter().any(|n| text.contains(n.as_str()))
}

/// Evaluates rules in order. The first match decides, unless it sets `continue`,
/// in which case later rules are evaluated too and their results are merged.
/// No match: nothing is notified and nothing is deleted.
pub fn evaluate(rules: &[Rule], mail: &MailMeta) -> Decision {
    let mut decision = Decision::default();
    for rule in rules.iter().filter(|r| r.matches(mail)) {
        decision.rules.push(rule.name.clone());
        for n in &rule.notify {
            if !decision.notify.contains(n) {
                decision.notify.push(n.clone());
            }
        }
        if let Some(action) = rule.delete {
            decision.delete = Some(decision.delete.map_or(action, |d| d.max(action)));
        }
        if !rule.continue_ {
            break;
        }
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use serde::Deserialize;
    use std::path::PathBuf;

    #[derive(Deserialize)]
    struct Fixture {
        config: serde_json::Value,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        mail: FixtureMail,
        expect: Expect,
    }

    #[derive(Deserialize)]
    struct FixtureMail {
        mailbox: Option<String>,
        from: String,
        #[serde(default)]
        to: Vec<String>,
        subject: String,
    }

    #[derive(Deserialize)]
    struct Expect {
        rules: Vec<String>,
        notify: Vec<String>,
        delete: Option<DeleteAction>,
    }

    fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/rules")
    }

    /// Runs every case in the shared, language-neutral fixtures.
    #[test]
    fn shared_rule_fixtures() {
        let mut files: Vec<_> = std::fs::read_dir(fixture_dir())
            .expect("fixtures/rules exists")
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no rule fixtures found");

        let mut ran = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let fixture: Fixture =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let config = Config::from_json_value(fixture.config, |_| None)
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            for case in fixture.cases {
                let mail = MailMeta {
                    mailbox: case.mail.mailbox,
                    from: case.mail.from,
                    to: case.mail.to,
                    subject: case.mail.subject,
                };
                let got = evaluate(&config.rules, &mail);
                let want = Decision {
                    rules: case.expect.rules,
                    notify: case.expect.notify,
                    delete: case.expect.delete,
                };
                assert_eq!(got, want, "{} / {}", file.display(), case.name);
                ran += 1;
            }
        }
        assert!(ran > 0);
    }

    /// Lists are watcher only, so they are tested here and not in the shared fixtures.
    #[test]
    fn a_list_matches_any_of_its_values() {
        let config = Config::from_json_value(
            serde_json::json!({
                "mailbox": [
                    { "name": "a", "host": "h", "username": "u", "password": "p" },
                    { "name": "b", "host": "h", "username": "u", "password": "p" },
                    { "name": "c", "host": "h", "username": "u", "password": "p" }
                ],
                "rule": [{
                    "name": "login",
                    "mailbox": ["a", "b"],
                    "from": ["@Bank.example", "no-reply@broker.example"],
                    "subject": ["Passkey", "ログイン"],
                    "notify": []
                }]
            }),
            |_| None,
        )
        .unwrap();
        let matches = |mailbox: Option<&str>, from: &str, subject: &str| {
            config.rules[0].matches(&MailMeta {
                mailbox: mailbox.map(Into::into),
                from: from.into(),
                to: vec![],
                subject: subject.into(),
            })
        };

        assert!(matches(Some("a"), "x@bank.example", "New passkey used"));
        assert!(matches(
            Some("b"),
            "No-Reply@Broker.example",
            "ログイン通知"
        ));
        // Every condition still has to match.
        assert!(!matches(Some("c"), "x@bank.example", "New passkey used"));
        assert!(!matches(None, "x@bank.example", "New passkey used"));
        assert!(!matches(Some("a"), "x@other.example", "New passkey used"));
        assert!(!matches(Some("a"), "x@bank.example", "Newsletter"));
    }

    #[test]
    fn no_rules_means_silent() {
        let d = evaluate(&[], &MailMeta::default());
        assert!(d.is_silent());
        assert_eq!(d, Decision::default());
    }
}
