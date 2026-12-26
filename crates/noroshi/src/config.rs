//! Configuration: loading and validating the watcher's TOML file.
//!
//! The file is parsed into raw serde structs first, then validated into the
//! public types below. Validation collects every problem it finds instead of
//! stopping at the first, so `noroshi check` can report them all at once.
//! Secrets given as `X_env` are resolved from the environment at load time.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Deserialize;

/// Default directory for the per-mailbox state files.
pub const DEFAULT_STATE_DIR: &str = "/var/lib/noroshi";
/// Default listen address of the web UI.
pub const DEFAULT_WEB_LISTEN: &str = "127.0.0.1:7878";
/// Default number of recent notifications kept for the web UI.
pub const DEFAULT_WEB_HISTORY: usize = 200;
/// Default IMAP port (implicit TLS).
pub const DEFAULT_IMAP_PORT: u16 = 993;
/// Default folder to watch.
pub const DEFAULT_FOLDER: &str = "INBOX";

/// A validated configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub state: StateConfig,
    /// `None` when the `[web]` section is absent: the web UI is not served.
    pub web: Option<WebConfig>,
    pub mailboxes: Vec<Mailbox>,
    pub notifiers: Vec<Notifier>,
    pub rules: Vec<Rule>,
}

/// Where the state files live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateConfig {
    pub dir: PathBuf,
}

/// The status page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConfig {
    pub listen: SocketAddr,
    pub history: usize,
}

/// One IMAP connection watching one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Secret,
    pub folder: String,
}

/// A named notification target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notifier {
    pub name: String,
    pub target: Target,
}

/// Where and how a notifier delivers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Slack {
        url: Secret,
    },
    Discord {
        url: Secret,
    },
    Teams {
        url: Secret,
    },
    GoogleChat {
        url: Secret,
    },
    Telegram {
        token: Secret,
        chat_id: String,
    },
    Webhook {
        url: Secret,
        headers: BTreeMap<String, Secret>,
    },
}

impl Target {
    /// The `type` value used in the configuration file.
    pub fn kind(&self) -> NotifierKind {
        match self {
            Target::Slack { .. } => NotifierKind::Slack,
            Target::Discord { .. } => NotifierKind::Discord,
            Target::Teams { .. } => NotifierKind::Teams,
            Target::GoogleChat { .. } => NotifierKind::GoogleChat,
            Target::Telegram { .. } => NotifierKind::Telegram,
            Target::Webhook { .. } => NotifierKind::Webhook,
        }
    }
}

/// The notifier `type` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotifierKind {
    Slack,
    Discord,
    Teams,
    GoogleChat,
    Telegram,
    Webhook,
}

impl fmt::Display for NotifierKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NotifierKind::Slack => "slack",
            NotifierKind::Discord => "discord",
            NotifierKind::Teams => "teams",
            NotifierKind::GoogleChat => "google-chat",
            NotifierKind::Telegram => "telegram",
            NotifierKind::Webhook => "webhook",
        })
    }
}

/// What a rule does to a matched message after its notifiers succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeleteAction {
    /// Move to the folder with the SPECIAL-USE `\Trash` attribute.
    Trash,
    /// Set `\Deleted` and `UID EXPUNGE` that one message.
    Expunge,
}

impl DeleteAction {
    /// The stronger of two actions: `Expunge` wins over `Trash`.
    pub fn max(self, other: DeleteAction) -> DeleteAction {
        if self == DeleteAction::Expunge || other == DeleteAction::Expunge {
            DeleteAction::Expunge
        } else {
            DeleteAction::Trash
        }
    }
}

/// A validated rule. Text conditions are stored lowercased. A condition with
/// several values matches when any of them does.
#[derive(Debug, Clone)]
pub struct Rule {
    pub name: String,
    pub mailbox: Option<Vec<String>>,
    pub from: Option<Vec<String>>,
    pub to: Option<String>,
    pub subject: Option<SubjectMatch>,
    pub notify: Vec<String>,
    pub continue_: bool,
    pub delete: Option<DeleteAction>,
}

/// How a rule matches the subject.
#[derive(Debug, Clone)]
pub enum SubjectMatch {
    /// Case-insensitive substrings, any of them; the needles are stored lowercased.
    Contains(Vec<String>),
    /// Regex as written (case-sensitive unless it uses `(?i)`).
    Regex(Regex),
}

/// A secret value. `Debug` never prints it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }

    /// The secret itself. Do not log the result.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// Why a configuration could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot parse the configuration: {0}")]
    Parse(String),
    #[error("invalid configuration:\n{}", .0.iter().map(|i| format!("  - {i}")).collect::<Vec<_>>().join("\n"))]
    Invalid(Vec<String>),
}

impl Config {
    /// Reads a TOML file and resolves `*_env` secrets from the process environment.
    pub fn from_path(path: &Path) -> Result<Config, ConfigError> {
        Config::from_toml_str(&read(path)?, |name| std::env::var(name).ok())
    }

    /// Reads a TOML file but checks only `[state]` and `[web]` and resolves no
    /// secret, so it works without the service's environment (`noroshi
    /// healthcheck`). The mailbox, notifier and rule lists are left empty.
    pub fn web_only_from_path(path: &Path) -> Result<Config, ConfigError> {
        Config::web_only_from_toml_str(&read(path)?)
    }

    /// [`Config::web_only_from_path`] on TOML text.
    pub fn web_only_from_toml_str(text: &str) -> Result<Config, ConfigError> {
        let mut raw: RawConfig =
            toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        raw.mailboxes.clear();
        raw.notifiers.clear();
        raw.rules.clear();
        raw.validate(&|_| None)
    }

    /// Parses TOML text; `env` looks up environment variables for `*_env` fields.
    pub fn from_toml_str(
        text: &str,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<Config, ConfigError> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        raw.validate(&env)
    }

    /// Parses the same structure from JSON (used by the shared test fixtures).
    #[cfg(test)]
    pub(crate) fn from_json_value(
        value: serde_json::Value,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<Config, ConfigError> {
        let raw: RawConfig =
            serde_json::from_value(value).map_err(|e| ConfigError::Parse(e.to_string()))?;
        raw.validate(&env)
    }
}

fn read(path: &Path) -> Result<String, ConfigError> {
    std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_path_buf(),
        source,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    state: Option<RawState>,
    web: Option<RawWeb>,
    #[serde(default, rename = "mailbox")]
    mailboxes: Vec<RawMailbox>,
    #[serde(default, rename = "notifier")]
    notifiers: Vec<RawNotifier>,
    #[serde(default, rename = "rule")]
    rules: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawState {
    dir: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWeb {
    listen: Option<String>,
    history: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMailbox {
    name: String,
    host: String,
    port: Option<u16>,
    username: String,
    password: Option<String>,
    password_env: Option<String>,
    folder: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNotifier {
    name: String,
    #[serde(rename = "type")]
    kind: NotifierKind,
    url: Option<String>,
    url_env: Option<String>,
    token: Option<String>,
    token_env: Option<String>,
    chat_id: Option<String>,
    headers: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    name: String,
    mailbox: Option<OneOrMany>,
    from: Option<OneOrMany>,
    to: Option<String>,
    subject: Option<OneOrMany>,
    subject_regex: Option<String>,
    notify: Vec<String>,
    #[serde(default, rename = "continue")]
    continue_: bool,
    delete: Option<DeleteAction>,
}

/// A condition given as one string or a list of alternatives.
#[derive(Deserialize)]
#[serde(untagged, expecting = "expected a string or a list of strings")]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

/// Collects validation problems.
struct Issues(Vec<String>);

impl Issues {
    fn push(&mut self, issue: String) {
        self.0.push(issue);
    }

    /// Resolves a secret given either directly or through an environment variable.
    fn secret(
        &mut self,
        ctx: &str,
        field: &str,
        value: Option<String>,
        env_name: Option<String>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Secret> {
        match (value, env_name) {
            (Some(_), Some(_)) => {
                self.push(format!(
                    "{ctx}: set either `{field}` or `{field}_env`, not both"
                ));
                None
            }
            (Some(v), None) if v.is_empty() => {
                self.push(format!("{ctx}: `{field}` is empty"));
                None
            }
            (Some(v), None) => Some(Secret(v)),
            (None, Some(name)) => match env(&name).filter(|v| !v.is_empty()) {
                Some(v) => Some(Secret(v)),
                None => {
                    self.push(format!(
                        "{ctx}: environment variable {name} (from `{field}_env`) is not set or empty"
                    ));
                    None
                }
            },
            (None, None) => {
                self.push(format!("{ctx}: `{field}` or `{field}_env` is required"));
                None
            }
        }
    }

    /// Reports a field that the notifier type does not use.
    fn unused<T>(&mut self, ctx: &str, field: &str, value: &Option<T>, used_by: &str) {
        if value.is_some() {
            self.push(format!("{ctx}: `{field}` is only used by {used_by}"));
        }
    }

    fn non_empty(&mut self, ctx: &str, field: &str, value: &str) {
        if value.trim().is_empty() {
            self.push(format!("{ctx}: `{field}` is empty"));
        }
    }

    /// The values of a condition; an empty list is reported.
    fn values(&mut self, ctx: &str, field: &str, value: Option<OneOrMany>) -> Option<Vec<String>> {
        let list = match value? {
            OneOrMany::One(v) => vec![v],
            OneOrMany::Many(list) => list,
        };
        if list.is_empty() {
            self.push(format!(
                "{ctx}: `{field}` is an empty list (it would match nothing; remove it instead)"
            ));
        }
        Some(list)
    }

    /// The values of a text condition, lowercased; an empty one is reported.
    fn text_values(
        &mut self,
        ctx: &str,
        field: &str,
        value: Option<OneOrMany>,
    ) -> Option<Vec<String>> {
        let problem = match &value {
            Some(OneOrMany::Many(_)) => "has an empty value",
            _ => "is empty",
        };
        let list = self.values(ctx, field, value)?;
        if list.iter().any(String::is_empty) {
            self.push(format!(
                "{ctx}: `{field}` {problem} (it would match everything; remove it instead)"
            ));
        }
        Some(list.iter().map(|v| v.to_lowercase()).collect())
    }

    fn unique_name(&mut self, seen: &mut HashSet<String>, kind: &str, name: &str) {
        if name.trim().is_empty() {
            self.push(format!("a {kind} has an empty `name`"));
        } else if !seen.insert(name.to_string()) {
            self.push(format!("{kind} name \"{name}\" is used more than once"));
        }
    }
}

impl RawConfig {
    fn validate(self, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        let mut issues = Issues(Vec::new());

        let state = StateConfig {
            dir: self
                .state
                .and_then(|s| s.dir)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_STATE_DIR)),
        };
        if state.dir.as_os_str().is_empty() {
            issues.push("state: `dir` is empty".into());
        }

        let web = self.web.map(|w| {
            let listen_text = w.listen.unwrap_or_else(|| DEFAULT_WEB_LISTEN.into());
            let listen = listen_text.parse().unwrap_or_else(|_| {
                issues.push(format!(
                    "web: `listen` must be an IP address and port such as {DEFAULT_WEB_LISTEN}, got \"{listen_text}\""
                ));
                DEFAULT_WEB_LISTEN.parse().expect("default listen address parses")
            });
            let history = w.history.unwrap_or(DEFAULT_WEB_HISTORY);
            if history == 0 {
                issues.push("web: `history` must be at least 1".into());
            }
            WebConfig { listen, history }
        });

        let mut mailbox_names = HashSet::new();
        for m in &self.mailboxes {
            issues.unique_name(&mut mailbox_names, "mailbox", &m.name);
        }
        let mut notifier_names = HashSet::new();
        for n in &self.notifiers {
            issues.unique_name(&mut notifier_names, "notifier", &n.name);
        }
        let mut rule_names = HashSet::new();
        for r in &self.rules {
            issues.unique_name(&mut rule_names, "rule", &r.name);
        }

        let mailboxes = self
            .mailboxes
            .into_iter()
            .filter_map(|m| {
                let ctx = format!("mailbox \"{}\"", m.name);
                issues.non_empty(&ctx, "host", &m.host);
                issues.non_empty(&ctx, "username", &m.username);
                let port = m.port.unwrap_or(DEFAULT_IMAP_PORT);
                if port == 0 {
                    issues.push(format!("{ctx}: `port` must not be 0"));
                }
                let folder = m.folder.unwrap_or_else(|| DEFAULT_FOLDER.into());
                issues.non_empty(&ctx, "folder", &folder);
                let password = issues.secret(&ctx, "password", m.password, m.password_env, env)?;
                Some(Mailbox {
                    name: m.name,
                    host: m.host,
                    port,
                    username: m.username,
                    password,
                    folder,
                })
            })
            .collect();

        let notifiers = self
            .notifiers
            .into_iter()
            .filter_map(|n| validate_notifier(n, &mut issues, env))
            .collect();

        let rules = self
            .rules
            .into_iter()
            .filter_map(|r| validate_rule(r, &mut issues, &mailbox_names, &notifier_names))
            .collect();

        if issues.0.is_empty() {
            Ok(Config {
                state,
                web,
                mailboxes,
                notifiers,
                rules,
            })
        } else {
            Err(ConfigError::Invalid(issues.0))
        }
    }
}

fn validate_notifier(
    n: RawNotifier,
    issues: &mut Issues,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<Notifier> {
    let ctx = format!("notifier \"{}\"", n.name);
    if n.kind != NotifierKind::Telegram {
        issues.unused(&ctx, "token", &n.token, "telegram");
        issues.unused(&ctx, "token_env", &n.token_env, "telegram");
        issues.unused(&ctx, "chat_id", &n.chat_id, "telegram");
    }
    if n.kind != NotifierKind::Webhook {
        issues.unused(&ctx, "headers", &n.headers, "webhook");
    }

    let target = match n.kind {
        NotifierKind::Telegram => {
            issues.unused(&ctx, "url", &n.url, "webhook-based types");
            issues.unused(&ctx, "url_env", &n.url_env, "webhook-based types");
            let token = issues.secret(&ctx, "token", n.token, n.token_env, env);
            let chat_id = match n.chat_id {
                Some(id) if !id.trim().is_empty() => Some(id),
                _ => {
                    issues.push(format!("{ctx}: `chat_id` is required"));
                    None
                }
            };
            Target::Telegram {
                token: token?,
                chat_id: chat_id?,
            }
        }
        kind => {
            let url = issues.secret(&ctx, "url", n.url, n.url_env, env)?;
            match kind {
                NotifierKind::Slack => Target::Slack { url },
                NotifierKind::Discord => Target::Discord { url },
                NotifierKind::Teams => Target::Teams { url },
                NotifierKind::GoogleChat => Target::GoogleChat { url },
                NotifierKind::Webhook => Target::Webhook {
                    url,
                    headers: n
                        .headers
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(k, v)| (k, Secret(v)))
                        .collect(),
                },
                NotifierKind::Telegram => unreachable!("handled above"),
            }
        }
    };
    Some(Notifier {
        name: n.name,
        target,
    })
}

fn validate_rule(
    r: RawRule,
    issues: &mut Issues,
    mailbox_names: &HashSet<String>,
    notifier_names: &HashSet<String>,
) -> Option<Rule> {
    let ctx = format!("rule \"{}\"", r.name);

    let mailbox = issues.values(&ctx, "mailbox", r.mailbox);
    for m in mailbox.iter().flatten() {
        if !mailbox_names.contains(m) {
            issues.push(format!("{ctx}: unknown mailbox \"{m}\""));
        }
    }
    for n in &r.notify {
        if !notifier_names.contains(n) {
            issues.push(format!("{ctx}: unknown notifier \"{n}\""));
        }
    }

    let from = issues.text_values(&ctx, "from", r.from);
    let to = issues
        .text_values(&ctx, "to", r.to.map(OneOrMany::One))
        .and_then(|mut v| v.pop());
    let subject_text = issues.text_values(&ctx, "subject", r.subject);

    let subject = match r.subject_regex {
        Some(pattern) => match Regex::new(&pattern) {
            Ok(re) => Some(SubjectMatch::Regex(re)),
            Err(e) => {
                issues.push(format!("{ctx}: `subject_regex` is not a valid regex: {e}"));
                return None;
            }
        },
        None => subject_text.map(SubjectMatch::Contains),
    };

    Some(Rule {
        name: r.name,
        mailbox,
        from,
        to,
        subject,
        notify: r.notify,
        continue_: r.continue_,
        delete: r.delete,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn invalid(text: &str) -> Vec<String> {
        match Config::from_toml_str(text, no_env) {
            Err(ConfigError::Invalid(issues)) => issues,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    const MINIMAL: &str = r#"
        [[notifier]]
        name = "ops"
        type = "slack"
        url = "https://hooks.slack.example/x"
    "#;

    #[test]
    fn web_only_needs_no_secret() {
        let text = r#"
            [web]
            listen = "0.0.0.0:7878"

            [[mailbox]]
            name = "alerts"
            host = "imap.example.com"
            username = "alerts"
            password_env = "NOT_SET"
        "#;
        assert!(Config::from_toml_str(text, no_env).is_err());
        let c = Config::web_only_from_toml_str(text).unwrap();
        assert_eq!(c.web.unwrap().listen.to_string(), "0.0.0.0:7878");
        assert!(c.mailboxes.is_empty());
    }

    #[test]
    fn web_only_still_checks_web_and_syntax() {
        match Config::web_only_from_toml_str("[web]\nlisten = \"nope\"\n") {
            Err(ConfigError::Invalid(issues)) => assert!(issues[0].starts_with("web: `listen`")),
            other => panic!("expected Invalid, got {other:?}"),
        }
        assert!(matches!(
            Config::web_only_from_toml_str("[[mailbox"),
            Err(ConfigError::Parse(_))
        ));
        assert!(Config::web_only_from_toml_str("").unwrap().web.is_none());
    }

    #[test]
    fn minimal_config_gets_defaults() {
        let c = Config::from_toml_str(MINIMAL, no_env).unwrap();
        assert_eq!(c.state.dir, PathBuf::from("/var/lib/noroshi"));
        assert!(c.web.is_none());
        assert!(c.mailboxes.is_empty());
        assert!(c.rules.is_empty());
        assert_eq!(c.notifiers[0].target.kind(), NotifierKind::Slack);
    }

    #[test]
    fn full_example_loads() {
        let text = r#"
            [state]
            dir = "/tmp/noroshi-state"

            [web]

            [[mailbox]]
            name = "alerts"
            host = "imap.gmail.com"
            username = "alerts@example.com"
            password_env = "ALERTS_PW"

            [[notifier]]
            name = "ops-slack"
            type = "slack"
            url_env = "SLACK_URL"

            [[notifier]]
            name = "tg"
            type = "telegram"
            token = "123:abc"
            chat_id = "-100"

            [[notifier]]
            name = "hook"
            type = "webhook"
            url = "https://example.invalid/hook"
            headers = { Authorization = "Bearer x" }

            [[rule]]
            name = "wordfence"
            from = "WordPress@Example.com"
            subject = "Wordfence"
            notify = ["ops-slack", "tg"]
            continue = true

            [[rule]]
            name = "news"
            mailbox = "alerts"
            subject_regex = "^\\[News\\]"
            notify = []
            delete = "trash"
        "#;
        let env = |name: &str| match name {
            "ALERTS_PW" => Some("app-password".to_string()),
            "SLACK_URL" => Some("https://hooks.slack.example/y".to_string()),
            _ => None,
        };
        let c = Config::from_toml_str(text, env).unwrap();

        assert_eq!(c.state.dir, PathBuf::from("/tmp/noroshi-state"));
        let web = c.web.unwrap();
        assert_eq!(web.listen.to_string(), "127.0.0.1:7878");
        assert_eq!(web.history, 200);

        let m = &c.mailboxes[0];
        assert_eq!((m.port, m.folder.as_str()), (993, "INBOX"));
        assert_eq!(m.password.expose(), "app-password");

        assert_eq!(
            c.notifiers[0].target,
            Target::Slack {
                url: Secret::new("https://hooks.slack.example/y")
            }
        );
        assert_eq!(
            c.notifiers[1].target,
            Target::Telegram {
                token: Secret::new("123:abc"),
                chat_id: "-100".into()
            }
        );
        let Target::Webhook { headers, .. } = &c.notifiers[2].target else {
            panic!("expected webhook");
        };
        assert_eq!(headers["Authorization"].expose(), "Bearer x");

        let r = &c.rules[0];
        assert_eq!(r.from, Some(vec!["wordpress@example.com".to_string()]));
        assert!(matches!(&r.subject, Some(SubjectMatch::Contains(s)) if s == &["wordfence"]));
        assert!(r.continue_);
        assert_eq!(r.delete, None);

        let r = &c.rules[1];
        assert!(matches!(&r.subject, Some(SubjectMatch::Regex(_))));
        assert_eq!(r.delete, Some(DeleteAction::Trash));
        assert!(r.notify.is_empty());
    }

    #[test]
    fn debug_output_hides_secrets() {
        let c = Config::from_toml_str(MINIMAL, no_env).unwrap();
        let shown = format!("{c:?}");
        assert!(!shown.contains("hooks.slack.example"), "{shown}");
        assert!(shown.contains("Secret(***)"));
    }

    #[test]
    fn unknown_fields_and_types_are_parse_errors() {
        let typo = "[[notifier]]\nname = \"a\"\ntype = \"slack\"\nurl = \"u\"\nurll = \"u\"\n";
        assert!(matches!(
            Config::from_toml_str(typo, no_env),
            Err(ConfigError::Parse(_))
        ));
        let bad_type = "[[notifier]]\nname = \"a\"\ntype = \"line\"\nurl = \"u\"\n";
        assert!(matches!(
            Config::from_toml_str(bad_type, no_env),
            Err(ConfigError::Parse(_))
        ));
        let bad_delete =
            format!("{MINIMAL}\n[[rule]]\nname = \"r\"\nnotify = []\ndelete = \"yes\"\n");
        assert!(matches!(
            Config::from_toml_str(&bad_delete, no_env),
            Err(ConfigError::Parse(_))
        ));
    }

    #[test]
    fn secret_needs_exactly_one_source() {
        let issues = invalid(
            r#"
            [[notifier]]
            name = "both"
            type = "slack"
            url = "u"
            url_env = "U"

            [[notifier]]
            name = "none"
            type = "discord"

            [[notifier]]
            name = "unset"
            type = "teams"
            url_env = "NOT_SET"
            "#,
        );
        assert_eq!(
            issues,
            vec![
                "notifier \"both\": set either `url` or `url_env`, not both",
                "notifier \"none\": `url` or `url_env` is required",
                "notifier \"unset\": environment variable NOT_SET (from `url_env`) is not set or empty",
            ]
        );
    }

    #[test]
    fn empty_env_value_counts_as_unset() {
        let text = "[[notifier]]\nname = \"a\"\ntype = \"slack\"\nurl_env = \"EMPTY\"\n";
        let result = Config::from_toml_str(text, |_| Some(String::new()));
        assert!(matches!(result, Err(ConfigError::Invalid(_))));
    }

    #[test]
    fn telegram_needs_token_and_chat_id_and_no_url() {
        let issues = invalid("[[notifier]]\nname = \"tg\"\ntype = \"telegram\"\nurl = \"u\"\n");
        assert_eq!(
            issues,
            vec![
                "notifier \"tg\": `url` is only used by webhook-based types",
                "notifier \"tg\": `token` or `token_env` is required",
                "notifier \"tg\": `chat_id` is required",
            ]
        );
    }

    #[test]
    fn fields_of_other_types_are_rejected() {
        let issues = invalid(
            "[[notifier]]\nname = \"s\"\ntype = \"slack\"\nurl = \"u\"\nchat_id = \"1\"\nheaders = { A = \"b\" }\n",
        );
        assert_eq!(
            issues,
            vec![
                "notifier \"s\": `chat_id` is only used by telegram",
                "notifier \"s\": `headers` is only used by webhook",
            ]
        );
    }

    #[test]
    fn names_must_be_unique_and_non_empty() {
        let issues = invalid(&format!(
            "{MINIMAL}{MINIMAL}\n[[rule]]\nname = \"\"\nnotify = []\n"
        ));
        assert_eq!(
            issues,
            vec![
                "notifier name \"ops\" is used more than once",
                "a rule has an empty `name`",
            ]
        );
    }

    #[test]
    fn rules_must_reference_known_names() {
        let issues = invalid(&format!(
            "{MINIMAL}\n[[rule]]\nname = \"r\"\nmailbox = \"nope\"\nnotify = [\"ops\", \"missing\"]\n"
        ));
        assert_eq!(
            issues,
            vec![
                "rule \"r\": unknown mailbox \"nope\"",
                "rule \"r\": unknown notifier \"missing\"",
            ]
        );
    }

    #[test]
    fn empty_conditions_and_bad_regex_are_rejected() {
        let issues = invalid(&format!(
            "{MINIMAL}\n[[rule]]\nname = \"r\"\nfrom = \"\"\nnotify = []\n\n[[rule]]\nname = \"re\"\nsubject_regex = \"(\"\nnotify = []\n"
        ));
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert_eq!(
            issues[0],
            "rule \"r\": `from` is empty (it would match everything; remove it instead)"
        );
        assert!(issues[1].starts_with("rule \"re\": `subject_regex` is not a valid regex"));
    }

    #[test]
    fn a_string_and_a_list_of_one_load_the_same() {
        let load = |value: &str| {
            let text = format!(
                "{MINIMAL}\n[[rule]]\nname = \"r\"\nfrom = {value}\nsubject = {value}\nnotify = []\n"
            );
            Config::from_toml_str(&text, no_env)
                .unwrap()
                .rules
                .remove(0)
        };
        let (one, list) = (load("\"Ab\""), load("[\"Ab\"]"));
        assert_eq!(one.from, Some(vec!["ab".to_string()]));
        assert_eq!(list.from, one.from);
        for r in [one, list] {
            assert!(matches!(&r.subject, Some(SubjectMatch::Contains(s)) if s == &["ab"]));
        }
    }

    #[test]
    fn bad_lists_are_rejected() {
        let issues = invalid(&format!(
            "{MINIMAL}\n[[rule]]\nname = \"r\"\nmailbox = [\"nope\", \"nada\"]\nfrom = []\nsubject = [\"a\", \"\"]\nnotify = []\n\n[[rule]]\nname = \"m\"\nmailbox = []\nnotify = []\n"
        ));
        assert_eq!(
            issues,
            vec![
                "rule \"r\": unknown mailbox \"nope\"",
                "rule \"r\": unknown mailbox \"nada\"",
                "rule \"r\": `from` is an empty list (it would match nothing; remove it instead)",
                "rule \"r\": `subject` has an empty value (it would match everything; remove it instead)",
                "rule \"m\": `mailbox` is an empty list (it would match nothing; remove it instead)",
            ]
        );
    }

    #[test]
    fn a_condition_of_another_type_names_what_is_expected() {
        let text = format!("{MINIMAL}\n[[rule]]\nname = \"r\"\nsubject = 1\nnotify = []\n");
        match Config::from_toml_str(&text, no_env) {
            Err(ConfigError::Parse(e)) => {
                assert!(e.contains("expected a string or a list of strings"), "{e}")
            }
            other => panic!("expected Parse, got {other:?}"),
        }
    }

    #[test]
    fn subject_regex_wins_over_subject() {
        let text = format!(
            "{MINIMAL}\n[[rule]]\nname = \"r\"\nsubject = \"a\"\nsubject_regex = \"b\"\nnotify = []\n"
        );
        let c = Config::from_toml_str(&text, no_env).unwrap();
        assert!(matches!(&c.rules[0].subject, Some(SubjectMatch::Regex(re)) if re.as_str() == "b"));
    }

    #[test]
    fn mailbox_and_web_values_are_checked() {
        let issues = invalid(
            r#"
            [web]
            listen = "localhost"
            history = 0

            [[mailbox]]
            name = "m"
            host = ""
            port = 0
            username = "u"
            password = "p"
            folder = ""
            "#,
        );
        assert_eq!(
            issues,
            vec![
                "web: `listen` must be an IP address and port such as 127.0.0.1:7878, got \"localhost\"",
                "web: `history` must be at least 1",
                "mailbox \"m\": `host` is empty",
                "mailbox \"m\": `port` must not be 0",
                "mailbox \"m\": `folder` is empty",
            ]
        );
    }

    #[test]
    fn invalid_error_lists_every_issue() {
        let err = ConfigError::Invalid(vec!["a".into(), "b".into()]);
        assert_eq!(err.to_string(), "invalid configuration:\n  - a\n  - b");
    }

    #[test]
    fn delete_action_max() {
        use DeleteAction::*;
        assert_eq!(Trash.max(Trash), Trash);
        assert_eq!(Trash.max(Expunge), Expunge);
        assert_eq!(Expunge.max(Trash), Expunge);
    }
}
