use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

use crate::Secret;

/// Where and how a notifier delivers.
///
/// The constructors ([`Target::slack`] and so on) check the values; a variant
/// built directly is taken as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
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
    /// A Slack incoming webhook.
    pub fn slack(url: Secret) -> Result<Target, TargetError> {
        check_url(&url)?;
        Ok(Target::Slack { url })
    }

    /// A Discord webhook.
    pub fn discord(url: Secret) -> Result<Target, TargetError> {
        check_url(&url)?;
        Ok(Target::Discord { url })
    }

    /// A Teams workflow webhook.
    pub fn teams(url: Secret) -> Result<Target, TargetError> {
        check_url(&url)?;
        Ok(Target::Teams { url })
    }

    /// A Google Chat webhook.
    pub fn google_chat(url: Secret) -> Result<Target, TargetError> {
        check_url(&url)?;
        Ok(Target::GoogleChat { url })
    }

    /// A Telegram chat, through the bot with this token.
    pub fn telegram(token: Secret, chat_id: impl Into<String>) -> Result<Target, TargetError> {
        let chat_id = chat_id.into();
        if token.expose().trim().is_empty() {
            return Err(TargetError::Empty("token"));
        }
        if chat_id.trim().is_empty() {
            return Err(TargetError::Empty("chat_id"));
        }
        Ok(Target::Telegram { token, chat_id })
    }

    /// Any endpoint that takes the generic JSON payload, with extra request headers.
    pub fn webhook(url: Secret, headers: BTreeMap<String, Secret>) -> Result<Target, TargetError> {
        check_url(&url)?;
        Ok(Target::Webhook { url, headers })
    }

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

/// Why a [`Target`] could not be made. Never contains the value itself.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TargetError {
    /// A required value is empty; holds its name.
    #[error("the {0} is empty")]
    Empty(&'static str),
    /// The URL cannot be parsed.
    #[error("the URL is not valid")]
    InvalidUrl,
    /// The URL is not `http://` or `https://`.
    #[error("the URL must start with http:// or https://")]
    Scheme,
}

fn check_url(url: &Secret) -> Result<(), TargetError> {
    let text = url.expose().trim();
    if text.is_empty() {
        return Err(TargetError::Empty("URL"));
    }
    if let Some((scheme, _)) = text.split_once("://")
        && !scheme.eq_ignore_ascii_case("http")
        && !scheme.eq_ignore_ascii_case("https")
    {
        return Err(TargetError::Scheme);
    }
    let parsed = reqwest::Url::parse(text).map_err(|_| TargetError::InvalidUrl)?;
    match parsed.scheme() {
        "http" | "https" => Ok(()),
        _ => Err(TargetError::Scheme),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhook_urls_are_checked() {
        let slack = |u: &str| Target::slack(Secret::new(u));
        assert_eq!(
            slack("https://hooks.slack.example/x"),
            Ok(Target::Slack {
                url: Secret::new("https://hooks.slack.example/x")
            })
        );
        assert!(slack("http://127.0.0.1:8080/x").is_ok());
        assert_eq!(slack(" "), Err(TargetError::Empty("URL")));
        assert_eq!(slack("hooks.slack.example/x"), Err(TargetError::InvalidUrl));
        assert_eq!(slack("https://"), Err(TargetError::InvalidUrl));
        assert_eq!(slack("ftp://example.invalid/x"), Err(TargetError::Scheme));
        assert_eq!(slack("mailto:a@example.invalid"), Err(TargetError::Scheme));

        let bad = || Secret::new("nope");
        assert!(Target::discord(bad()).is_err());
        assert!(Target::teams(bad()).is_err());
        assert!(Target::google_chat(bad()).is_err());
        assert!(Target::webhook(bad(), BTreeMap::new()).is_err());
    }

    #[test]
    fn telegram_needs_a_token_and_a_chat() {
        assert!(Target::telegram(Secret::new("123:abc"), "-100").is_ok());
        assert_eq!(
            Target::telegram(Secret::new(""), "-100"),
            Err(TargetError::Empty("token"))
        );
        assert_eq!(
            Target::telegram(Secret::new("123:abc"), " "),
            Err(TargetError::Empty("chat_id"))
        );
    }

    #[test]
    fn errors_do_not_reveal_the_url() {
        let e = Target::slack(Secret::new("ftp://example.invalid/secret-token")).unwrap_err();
        assert!(!format!("{e} {e:?}").contains("secret-token"));
    }
}
