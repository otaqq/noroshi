//! Per-notifier request bodies. Pure: builds the URL, headers and JSON, sends nothing.
//!
//! Every text is cut to the vendor's limit before sending, because Slack and
//! Discord reject an over-long message outright instead of truncating it.
//! Lengths are counted in UTF-16 code units, which is never less than the
//! character count the vendors use, so the cut is always on the safe side.

use serde_json::{Value, json};

use super::Notification;
use crate::config::{Secret, Target};

/// Base URL of the Telegram Bot API.
pub const TELEGRAM_API: &str = "https://api.telegram.org";

/// An HTTP POST with a JSON body. The URL can contain a token, so it is a `Secret`.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: Secret,
    pub headers: Vec<(String, Secret)>,
    pub body: Value,
}

/// Builds the request that delivers `n` to `target`.
pub fn build(target: &Target, n: &Notification) -> Request {
    let (url, body) = match target {
        Target::Slack { url } => (url.clone(), slack(n)),
        Target::Discord { url } => (url.clone(), discord(n)),
        Target::Teams { url } => (url.clone(), teams(n)),
        Target::GoogleChat { url } => (url.clone(), google_chat(n)),
        Target::Telegram { token, chat_id } => (
            Secret::new(format!("{TELEGRAM_API}/bot{}/sendMessage", token.expose())),
            telegram(n, chat_id),
        ),
        Target::Webhook { url, .. } => (url.clone(), webhook(n)),
    };
    let headers = match target {
        Target::Webhook { headers, .. } => headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Vec::new(),
    };
    Request { url, headers, body }
}

const NO_SUBJECT: &str = "(no subject)";

fn title(n: &Notification) -> &str {
    if n.title.trim().is_empty() {
        NO_SUBJECT
    } else {
        &n.title
    }
}

/// `(label, value)` pairs shown under the title; empty values are left out.
fn meta(n: &Notification) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if !n.from.is_empty() {
        out.push(("From", n.from.clone()));
    }
    if !n.to.is_empty() {
        out.push(("To", n.to.join(", ")));
    }
    if let Some(d) = &n.date {
        out.push(("Date", d.clone()));
    }
    if !n.rule.is_empty() {
        out.push(("Rule", n.rule.clone()));
    }
    if let Some(m) = &n.mailbox {
        out.push(("Mailbox", m.clone()));
    }
    out
}

/// Title, meta lines and body as one plain text, for notifiers with a single text field.
fn plain_text(n: &Notification) -> String {
    let mut text = String::from(title(n));
    for (label, value) in meta(n) {
        text.push_str(&format!("\n{label}: {value}"));
    }
    if !n.body.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(n.body.trim_end());
    }
    text
}

fn slack(n: &Notification) -> Value {
    let plain = |text: String| json!({ "type": "plain_text", "text": text, "emoji": false });
    let mut blocks = vec![json!({ "type": "header", "text": plain(truncate(title(n), 150)) })];
    if !n.body.trim().is_empty() {
        // rich_text, not a section's plain_text: Slack's clients fold the line breaks of plain_text. Its `text`
        // element is shown as typed too, without markup or mentions.
        let body = json!({ "type": "text", "text": truncate(n.body.trim_end(), 3000) });
        blocks.push(json!({
            "type": "rich_text",
            "elements": [{ "type": "rich_text_section", "elements": [body] }],
        }));
    }
    let meta_line = meta(n)
        .into_iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("  |  ");
    if !meta_line.is_empty() {
        blocks.push(json!({ "type": "context", "elements": [plain(truncate(&meta_line, 2000))] }));
    }
    // `text` is the fallback for notifications; Slack parses it as mrkdwn, so escape it.
    json!({ "text": slack_escape(&truncate(title(n), 3000)), "blocks": blocks })
}

/// Escapes the three characters Slack treats as control characters in mrkdwn.
fn slack_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn discord(n: &Notification) -> Value {
    const TOTAL: usize = 6000;
    let title = truncate(title(n), 256);
    let fields: Vec<(String, String)> = meta(n)
        .into_iter()
        .filter(|(k, _)| *k != "Date")
        .map(|(k, v)| (k.to_string(), truncate(&v, 1024)))
        .collect();
    let used = utf16_len(&title)
        + fields
            .iter()
            .map(|(k, v)| utf16_len(k) + utf16_len(v))
            .sum::<usize>();
    let description = truncate(n.body.trim_end(), 4096.min(TOTAL.saturating_sub(used)));

    let mut embed = json!({
        "title": title,
        "fields": fields
            .into_iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "inline": false }))
            .collect::<Vec<_>>(),
    });
    if !description.trim().is_empty() {
        embed["description"] = json!(description);
    }
    if let Some(d) = &n.date {
        embed["timestamp"] = json!(d);
    }
    // Never ping anyone because an email happened to contain @everyone or <@id>.
    json!({ "allowed_mentions": { "parse": [] }, "embeds": [embed] })
}

fn teams(n: &Notification) -> Value {
    let mut body = vec![json!({
        "type": "TextBlock",
        "text": truncate(title(n), 1000),
        "weight": "Bolder",
        "size": "Medium",
        "wrap": true,
    })];
    let facts: Vec<Value> = meta(n)
        .into_iter()
        .map(|(k, v)| json!({ "title": k, "value": truncate(&v, 1000) }))
        .collect();
    if !facts.is_empty() {
        body.push(json!({ "type": "FactSet", "facts": facts }));
    }
    if !n.body.trim().is_empty() {
        body.push(json!({ "type": "TextBlock", "text": truncate(n.body.trim_end(), 20000), "wrap": true }));
    }
    json!({
        "type": "message",
        "attachments": [{
            "contentType": "application/vnd.microsoft.card.adaptive",
            "contentUrl": null,
            "content": {
                "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                "type": "AdaptiveCard",
                "version": "1.4",
                "body": body,
            },
        }],
    })
}

fn google_chat(n: &Notification) -> Value {
    json!({ "text": truncate(&plain_text(n), 4096) })
}

fn telegram(n: &Notification, chat_id: &str) -> Value {
    // No parse_mode: plain text, so nothing in the mail needs escaping.
    json!({
        "chat_id": chat_id,
        "text": truncate(&plain_text(n), 4096),
        "link_preview_options": { "is_disabled": true },
    })
}

fn webhook(n: &Notification) -> Value {
    let mut body = json!({
        "source": "noroshi",
        "rule": n.rule,
        "title": n.title,
        "body": n.body,
        "from": n.from,
        "to": n.to,
    });
    if let Some(m) = &n.mailbox {
        body["mailbox"] = json!(m);
    }
    if let Some(d) = &n.date {
        body["date"] = json!(d);
    }
    body
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Cuts `s` to at most `max` UTF-16 code units, ending with "…" when cut.
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if utf16_len(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let len = c.len_utf16();
        if used + len > max - 1 {
            break;
        }
        out.push(c);
        used += len;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample() -> Notification {
        Notification {
            title: "[Wordfence Alert] example.com Admin login".into(),
            body: "A user with username \"admin\" logged in.\n".into(),
            from: "wordpress@example.com".into(),
            to: vec!["alerts@example.com".into()],
            date: Some("2026-11-04T05:36:17+09:00".into()),
            rule: "wordfence".into(),
            mailbox: Some("alerts".into()),
        }
    }

    fn url(u: &str) -> Secret {
        Secret::new(u)
    }

    #[test]
    fn truncate_counts_utf16_and_marks_the_cut() {
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(truncate("abcd", 3), "ab…");
        assert_eq!(truncate("不正ログイン", 4), "不正ロ…");
        // 😀 is two UTF-16 units: it does not fit in the 2 units left before "…".
        assert_eq!(truncate("a😀b", 3), "a…");
        assert_eq!(truncate("abc", 0), "");
        assert!(utf16_len(&truncate(&"x".repeat(10_000), 3000)) <= 3000);
    }

    #[test]
    fn slack_uses_header_rich_text_context_and_escapes_the_fallback() {
        let mut n = sample();
        n.title = "<!channel> & <b>".into();
        let r = build(
            &Target::Slack {
                url: url("https://hooks.slack.example/x"),
            },
            &n,
        );
        assert_eq!(r.url.expose(), "https://hooks.slack.example/x");
        assert!(r.headers.is_empty());
        let b = &r.body;
        assert_eq!(b["text"], "&lt;!channel&gt; &amp; &lt;b&gt;");
        assert_eq!(b["blocks"][0]["type"], "header");
        assert_eq!(b["blocks"][0]["text"]["type"], "plain_text");
        assert_eq!(b["blocks"][0]["text"]["text"], "<!channel> & <b>");
        assert_eq!(b["blocks"][1]["type"], "rich_text");
        assert_eq!(b["blocks"][1]["elements"][0]["type"], "rich_text_section");
        assert_eq!(b["blocks"][1]["elements"][0]["elements"][0]["type"], "text");
        assert_eq!(
            b["blocks"][1]["elements"][0]["elements"][0]["text"],
            "A user with username \"admin\" logged in."
        );
        let ctx = b["blocks"][2]["elements"][0]["text"].as_str().unwrap();
        assert!(ctx.contains("From: wordpress@example.com"), "{ctx}");
        assert!(ctx.contains("Rule: wordfence"), "{ctx}");
    }

    #[test]
    fn slack_respects_block_limits_and_omits_an_empty_body() {
        let mut n = sample();
        n.title = "t".repeat(500);
        n.body = "b".repeat(10_000);
        let b = slack(&n);
        assert_eq!(
            utf16_len(b["blocks"][0]["text"]["text"].as_str().unwrap()),
            150
        );
        assert_eq!(
            utf16_len(
                b["blocks"][1]["elements"][0]["elements"][0]["text"]
                    .as_str()
                    .unwrap()
            ),
            3000
        );

        n.body = "  \n".into();
        n.title = String::new();
        let b = slack(&n);
        assert_eq!(b["blocks"][0]["text"]["text"], NO_SUBJECT);
        assert_eq!(b["blocks"][1]["type"], "context");
    }

    #[test]
    fn discord_disables_mentions_and_stays_under_the_total() {
        let r = build(
            &Target::Discord {
                url: url("https://discord.example/w"),
            },
            &sample(),
        );
        let b = &r.body;
        assert_eq!(b["allowed_mentions"]["parse"], json!([]));
        let e = &b["embeds"][0];
        assert_eq!(e["title"], "[Wordfence Alert] example.com Admin login");
        assert_eq!(
            e["description"],
            "A user with username \"admin\" logged in."
        );
        assert_eq!(e["timestamp"], "2026-11-04T05:36:17+09:00");
        assert_eq!(
            e["fields"][0],
            json!({ "name": "From", "value": "wordpress@example.com", "inline": false })
        );

        let mut n = sample();
        n.title = "t".repeat(1000);
        n.body = "b".repeat(10_000);
        n.to = vec!["x".repeat(5000)];
        let e = &discord(&n)["embeds"][0];
        let mut total =
            utf16_len(e["title"].as_str().unwrap()) + utf16_len(e["description"].as_str().unwrap());
        for f in e["fields"].as_array().unwrap() {
            let v = f["value"].as_str().unwrap();
            assert!(utf16_len(v) <= 1024);
            total += utf16_len(f["name"].as_str().unwrap()) + utf16_len(v);
        }
        assert_eq!(utf16_len(e["title"].as_str().unwrap()), 256);
        assert!(total <= 6000, "{total}");
    }

    #[test]
    fn teams_sends_an_adaptive_card_message() {
        let r = build(
            &Target::Teams {
                url: url("https://teams.example/w"),
            },
            &sample(),
        );
        let b = &r.body;
        assert_eq!(b["type"], "message");
        let a = &b["attachments"][0];
        assert_eq!(a["contentType"], "application/vnd.microsoft.card.adaptive");
        assert_eq!(a["content"]["type"], "AdaptiveCard");
        let body = a["content"]["body"].as_array().unwrap();
        assert_eq!(body[0]["text"], "[Wordfence Alert] example.com Admin login");
        assert_eq!(body[1]["type"], "FactSet");
        assert_eq!(body[2]["text"], "A user with username \"admin\" logged in.");
    }

    #[test]
    fn google_chat_and_telegram_send_one_plain_text() {
        let expected = "[Wordfence Alert] example.com Admin login\n\
                        From: wordpress@example.com\n\
                        To: alerts@example.com\n\
                        Date: 2026-11-04T05:36:17+09:00\n\
                        Rule: wordfence\n\
                        Mailbox: alerts\n\
                        \n\
                        A user with username \"admin\" logged in.";

        let r = build(
            &Target::GoogleChat {
                url: url("https://chat.example/w"),
            },
            &sample(),
        );
        assert_eq!(r.body, json!({ "text": expected }));

        let r = build(
            &Target::Telegram {
                token: Secret::new("123:abc"),
                chat_id: "-100".into(),
            },
            &sample(),
        );
        assert_eq!(
            r.url.expose(),
            "https://api.telegram.org/bot123:abc/sendMessage"
        );
        assert_eq!(r.body["chat_id"], "-100");
        assert_eq!(r.body["text"], expected);
        assert!(r.body.get("parse_mode").is_none());

        let mut n = sample();
        n.body = "あ".repeat(10_000);
        assert_eq!(utf16_len(telegram(&n, "1")["text"].as_str().unwrap()), 4096);
    }

    #[test]
    fn webhook_sends_the_generic_payload_with_headers() {
        let headers = BTreeMap::from([("Authorization".to_string(), Secret::new("Bearer t"))]);
        let r = build(
            &Target::Webhook {
                url: url("https://example.invalid/hook"),
                headers,
            },
            &sample(),
        );
        assert_eq!(
            r.headers,
            vec![("Authorization".to_string(), Secret::new("Bearer t"))]
        );
        assert_eq!(
            r.body,
            json!({
                "source": "noroshi",
                "rule": "wordfence",
                "mailbox": "alerts",
                "title": "[Wordfence Alert] example.com Admin login",
                "body": "A user with username \"admin\" logged in.\n",
                "from": "wordpress@example.com",
                "to": ["alerts@example.com"],
                "date": "2026-11-04T05:36:17+09:00",
            })
        );

        let mut n = sample();
        n.mailbox = None;
        n.date = None;
        let b = webhook(&n);
        assert!(b.get("mailbox").is_none() && b.get("date").is_none());
    }

    /// A file of `fixtures/payloads/`: notifications and the body each
    /// notifier type sends for them.
    #[derive(serde::Deserialize, serde::Serialize)]
    struct PayloadFixture {
        description: String,
        telegram_chat_id: String,
        cases: Vec<PayloadCase>,
    }

    #[derive(serde::Deserialize, serde::Serialize)]
    struct PayloadCase {
        name: String,
        notification: FixtureNotification,
        /// Request body by notifier `type`.
        expect: BTreeMap<String, Value>,
    }

    /// A [`Notification`] as a fixture gives it; the texts are fixture strings.
    #[derive(serde::Deserialize, serde::Serialize)]
    struct FixtureNotification {
        title: Value,
        body: Value,
        from: Value,
        to: Vec<Value>,
        date: Option<String>,
        rule: String,
        mailbox: Option<String>,
    }

    /// A fixture string: as written, or `{"repeat": s, "times": n}`.
    fn fixture_text(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Object(o) => o["repeat"]
                .as_str()
                .unwrap()
                .repeat(o["times"].as_u64().unwrap() as usize),
            other => panic!("not a fixture string: {other}"),
        }
    }

    fn fixture_notification(f: &FixtureNotification) -> Notification {
        Notification {
            title: fixture_text(&f.title),
            body: fixture_text(&f.body),
            from: fixture_text(&f.from),
            to: f.to.iter().map(fixture_text).collect(),
            date: f.date.clone(),
            rule: f.rule.clone(),
            mailbox: f.mailbox.clone(),
        }
    }

    fn fixture_bodies(n: &Notification, telegram_chat_id: &str) -> BTreeMap<String, Value> {
        let u = || url("https://example.invalid/hook");
        let targets = [
            ("slack", Target::Slack { url: u() }),
            ("discord", Target::Discord { url: u() }),
            ("teams", Target::Teams { url: u() }),
            ("google-chat", Target::GoogleChat { url: u() }),
            (
                "telegram",
                Target::Telegram {
                    token: Secret::new("t"),
                    chat_id: telegram_chat_id.into(),
                },
            ),
            (
                "webhook",
                Target::Webhook {
                    url: u(),
                    headers: BTreeMap::new(),
                },
            ),
        ];
        targets
            .into_iter()
            .map(|(kind, t)| (kind.to_string(), build(&t, n).body))
            .collect()
    }

    /// Runs every case of the shared payload fixtures, which the other
    /// implementations run too. `NOROSHI_BLESS=1` rewrites their `expect`
    /// from this implementation instead; review the diff before committing.
    #[test]
    fn shared_payload_fixtures() {
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/payloads");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .expect("fixtures/payloads exists")
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no payload fixtures found");
        let bless = std::env::var_os("NOROSHI_BLESS").is_some();

        let mut ran = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let mut fixture: PayloadFixture =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            for case in &mut fixture.cases {
                let got = fixture_bodies(
                    &fixture_notification(&case.notification),
                    &fixture.telegram_chat_id,
                );
                if bless {
                    case.expect = got;
                } else {
                    assert_eq!(got, case.expect, "{}: {}", file.display(), case.name);
                }
                ran += 1;
            }
            if bless {
                let out = serde_json::to_string_pretty(&fixture).unwrap() + "\n";
                std::fs::write(&file, out).unwrap();
            }
        }
        assert!(ran > 0);
    }
}
