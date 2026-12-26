//! `noroshi check`: what can be known before mail arrives.

use crate::config::{Config, DeleteAction, Mailbox};
use crate::watch::DeleteSupport;

/// Rules that would delete mail in `mailbox` but cannot on this server, one
/// line per rule. Rules restricted to another mailbox are skipped.
pub fn delete_problems(config: &Config, mailbox: &Mailbox, support: &DeleteSupport) -> Vec<String> {
    config
        .rules
        .iter()
        .filter(|r| {
            r.mailbox
                .as_ref()
                .is_none_or(|names| names.contains(&mailbox.name))
        })
        .filter_map(|r| {
            let action = r.delete?;
            let problem = support.check(action, &mailbox.folder).err()?;
            Some(format!(
                "rule \"{}\": cannot {} in \"{}\": {problem}",
                r.name,
                match action {
                    DeleteAction::Trash => "move mail to the trash",
                    DeleteAction::Expunge => "expunge mail",
                },
                mailbox.folder
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::from_toml_str(
            r#"
            [[mailbox]]
            name = "a"
            host = "imap.example.com"
            username = "u"
            password = "p"

            [[mailbox]]
            name = "b"
            host = "imap.example.com"
            username = "u"
            password = "p"

            [[rule]]
            name = "trash-anywhere"
            subject = "x"
            notify = []
            delete = "trash"

            [[rule]]
            name = "expunge-in-b"
            mailbox = "b"
            notify = []
            delete = "expunge"

            [[rule]]
            name = "keep"
            notify = []
            "#,
            |_| None,
        )
        .unwrap()
    }

    #[test]
    fn a_rule_for_several_mailboxes_is_checked_in_each() {
        let mut c = config();
        c.rules.retain(|r| r.name == "expunge-in-b");
        c.rules[0].mailbox = Some(vec!["a".into(), "b".into()]);
        let none = DeleteSupport::default();
        for m in &c.mailboxes {
            assert_eq!(delete_problems(&c, m, &none).len(), 1, "{}", m.name);
        }
    }

    #[test]
    fn reports_only_rules_that_apply_to_the_mailbox_and_cannot_run() {
        let c = config();
        let no_uidplus = DeleteSupport {
            trash: Some("Trash".into()),
            can_move: true,
            uidplus: false,
        };
        assert!(delete_problems(&c, &c.mailboxes[0], &no_uidplus).is_empty());
        assert_eq!(
            delete_problems(&c, &c.mailboxes[1], &no_uidplus),
            [
                "rule \"expunge-in-b\": cannot expunge mail in \"INBOX\": the server lacks UIDPLUS, needed to expunge one message"
            ]
        );
        assert_eq!(
            delete_problems(&c, &c.mailboxes[0], &DeleteSupport::default()),
            [
                "rule \"trash-anywhere\": cannot move mail to the trash in \"INBOX\": no folder has the SPECIAL-USE attribute \\Trash"
            ]
        );
    }
}
