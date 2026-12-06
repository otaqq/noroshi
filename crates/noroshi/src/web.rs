//! The watcher's HTTP listener (`[web]`): the status page at `/` and
//! `/healthz` for health checks.
//!
//! The listener has no authentication; it binds to loopback by default.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::State;
use axum::response::Html;
use axum::routing::get;
use tokio::net::TcpListener;

use crate::status::{Connection, Status};

/// How long `noroshi healthcheck` waits for `/healthz`.
pub const HEALTHCHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Errors from [`healthcheck`].
#[derive(Debug, thiserror::Error)]
pub enum HealthError {
    #[error("cannot set up the HTTP client: {0}")]
    Client(String),
    #[error("cannot reach {url}: {reason}")]
    Unreachable { url: String, reason: String },
    #[error("{url} answered {status}")]
    Status { url: String, status: u16 },
}

/// How often the status page reloads itself, in seconds.
const RELOAD_SECS: u32 = 30;

/// The routes served on `[web] listen`.
pub fn router(status: Arc<Status>) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/healthz", get(healthz))
        .with_state(status)
}

/// `GET /`: the status page.
async fn page(State(status): State<Arc<Status>>) -> Html<String> {
    Html(render(&status, SystemTime::now()))
}

/// `GET /healthz`: 200 while the process serves requests.
async fn healthz() -> &'static str {
    "ok\n"
}

/// Serves [`router`] on `listener` until the task is dropped.
pub async fn serve(listener: TcpListener, status: Arc<Status>) -> std::io::Result<()> {
    axum::serve(listener, router(status)).await
}

/// The status page as of `now`.
fn render(status: &Status, now: SystemTime) -> String {
    let mut mailbox_rows = String::new();
    for m in status.mailboxes() {
        let v = m.view();
        let (class, state) = match &v.connection {
            Connection::Connecting => ("", format!("connecting since {}", when(v.since, now))),
            Connection::Watching => ("ok", format!("watching since {}", when(v.since, now))),
            Connection::Retrying { error, retry_at } => {
                let retry = match retry_at.duration_since(now) {
                    Ok(d) if d.as_secs() > 0 => format!("retry in {}", span(d)),
                    _ => "retrying now".to_string(),
                };
                ("fail", format!("{} &mdash; {retry}", escape(error)))
            }
        };
        let waits = match v.idle {
            Some(true) => "IDLE",
            Some(false) => "polling",
            None => "&ndash;",
        };
        let last_response = v
            .last_response
            .map_or("&ndash;".to_string(), |t| when(t, now));
        let last_uid = v.last_uid.map_or("&ndash;".to_string(), |u| u.to_string());
        let _ = writeln!(
            mailbox_rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"{class}\">{state}</td>\
             <td>{waits}</td><td>{last_response}</td><td>{last_uid}</td></tr>",
            escape(&m.name),
            escape(&m.account),
            escape(&m.folder),
        );
    }
    let history = status.history();
    let recent = history.recent();
    let notifications = if recent.is_empty() {
        "<p class=\"muted\">None since the start.</p>".to_string()
    } else {
        let mut rows = String::new();
        for n in &recent {
            let mut results = String::new();
            for r in &n.results {
                let via = if r.rule.is_empty() {
                    String::new()
                } else {
                    format!(" <span class=\"muted\">(rule {})</span>", escape(&r.rule))
                };
                let outcome = match &r.error {
                    None => "<span class=\"ok\">sent</span>".to_string(),
                    Some(e) => format!("<span class=\"fail\">failed: {}</span>", escape(e)),
                };
                let _ = write!(
                    results,
                    "<div>{}{via}: {outcome}</div>",
                    escape(&r.notifier)
                );
            }
            let _ = writeln!(
                rows,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{results}</td></tr>",
                when(n.at, now),
                escape(&n.mailbox),
                n.uid,
                escape(&n.from),
                escape(&n.subject),
            );
        }
        format!(
            "<table>\n<thead><tr><th>Time</th><th>Mailbox</th><th>UID</th><th>From</th><th>Subject</th><th>Notifiers</th></tr></thead>\n<tbody>\n{rows}</tbody>\n</table>"
        )
    };
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="{RELOAD_SECS}">
<title>noroshi</title>
<style>
body {{ font-family: system-ui, sans-serif; margin: 1.5rem; color: #222; background: #fff; }}
table {{ border-collapse: collapse; }}
th, td {{ text-align: left; padding: .3rem .8rem; border-bottom: 1px solid #ddd; vertical-align: top; }}
.ok {{ color: #1a7f37; }}
.fail {{ color: #cf222e; }}
.muted {{ color: #666; }}
@media (prefers-color-scheme: dark) {{
  body {{ color: #ddd; background: #111; }}
  th, td {{ border-color: #333; }}
  .ok {{ color: #3fb950; }}
  .fail {{ color: #f85149; }}
  .muted {{ color: #999; }}
}}
</style>
</head>
<body>
<h1>noroshi</h1>
<p class="muted">Version {version}, started {started}. This page reloads every {RELOAD_SECS} s.</p>
<h2>Mailboxes</h2>
<table>
<thead><tr><th>Mailbox</th><th>Account</th><th>Folder</th><th>State</th><th>Waits with</th><th>Last server response</th><th>Last UID</th></tr></thead>
<tbody>
{mailbox_rows}</tbody>
</table>
<h2>Recent notifications</h2>
<p class="muted">The last {capacity} are kept in memory, newest first, and lost on restart.</p>
{notifications}
</body>
</html>
"#,
        version = env!("CARGO_PKG_VERSION"),
        started = when(status.started(), now),
        capacity = history.capacity(),
    )
}

/// A point in time for the page: `2026-12-06 03:49:55 UTC (12 s ago)`.
fn when(t: SystemTime, now: SystemTime) -> String {
    let ago = now.duration_since(t).unwrap_or_default();
    format!("{} ({} ago)", utc(t), span(ago))
}

/// A duration, rounded down to its largest unit: `12 s`, `5 min`, `3 h`, `2 d`.
fn span(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        3600..172_800 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86_400),
    }
}

/// `t` as `YYYY-MM-DD hh:mm:ss UTC` (the civil-from-days algorithm by Howard Hinnant).
fn utc(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Escapes text for HTML content and attribute values.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The address a client on the same host connects to for `listen`: an
/// unspecified address (`0.0.0.0`, `::`) is reached through loopback.
pub fn local_address(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

/// `noroshi healthcheck`: `GET /healthz` on the listener of a running
/// watcher; `Ok` on status 200.
pub async fn healthcheck(listen: SocketAddr, timeout: Duration) -> Result<(), HealthError> {
    let url = format!("http://{}/healthz", local_address(listen));
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(
            crate::tls::client_config().map_err(|e| HealthError::Client(e.to_string()))?,
        )
        .timeout(timeout)
        .build()
        .map_err(|e| HealthError::Client(e.to_string()))?;
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| HealthError::Unreachable {
            url: url.clone(),
            reason: root_cause(&e),
        })?;
    match response.status().as_u16() {
        200 => Ok(()),
        status => Err(HealthError::Status { url, status }),
    }
}

/// The innermost source of an error, such as "Connection refused (os error
/// 111)" (reqwest's own text repeats the URL and the layers in between).
fn root_cause(e: &dyn std::error::Error) -> String {
    let mut cause = e;
    while let Some(source) = cause.source() {
        cause = source;
    }
    cause.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Mailbox, Secret};
    use crate::status::{Notification, NotifierResult};

    fn mailbox(name: &str) -> Mailbox {
        Mailbox {
            name: name.into(),
            host: "imap.example.com".into(),
            port: 993,
            username: "alerts@example.com".into(),
            password: Secret::new("pw"),
            folder: "INBOX".into(),
        }
    }

    fn status() -> Arc<Status> {
        Arc::new(Status::new(&[mailbox("alerts")], 10))
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .tls_backend_preconfigured(crate::tls::client_config().unwrap())
            .build()
            .unwrap()
    }

    async fn start_with(status: Arc<Status>) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener, status));
        addr
    }

    async fn start() -> SocketAddr {
        start_with(status()).await
    }

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn utc_formats_dates_across_leap_years_and_month_ends() {
        let cases = [
            (0, "1970-01-01 00:00:00 UTC"),
            (951_782_400, "2000-02-29 00:00:00 UTC"),
            (951_868_799, "2000-02-29 23:59:59 UTC"),
            (1_798_693_200, "2026-12-31 05:00:00 UTC"),
            (1_798_761_599, "2026-12-31 23:59:59 UTC"),
            (1_798_761_600, "2027-01-01 00:00:00 UTC"),
            (4_107_542_400, "2100-03-01 00:00:00 UTC"),
        ];
        for (secs, want) in cases {
            assert_eq!(utc(at(secs)), want, "{secs}");
        }
    }

    #[test]
    fn span_uses_the_largest_whole_unit() {
        let cases = [
            (0, "0 s"),
            (59, "59 s"),
            (60, "1 min"),
            (3599, "59 min"),
            (3600, "1 h"),
            (172_799, "47 h"),
            (172_800, "2 d"),
        ];
        for (secs, want) in cases {
            assert_eq!(span(Duration::from_secs(secs)), want);
        }
    }

    #[test]
    fn when_shows_the_time_and_how_long_ago() {
        assert_eq!(
            when(at(1_798_693_200), at(1_798_693_212)),
            "2026-12-31 05:00:00 UTC (12 s ago)"
        );
        // A clock that went backwards is shown as just now
        assert!(when(at(10), at(5)).ends_with("(0 s ago)"));
    }

    #[test]
    fn escape_covers_markup_and_quotes() {
        assert_eq!(
            escape(r#"<a href="x" title='y'>&</a>"#),
            "&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;"
        );
    }

    #[test]
    fn the_page_shows_each_mailbox_state() {
        let status = Status::new(
            &[
                mailbox("connecting"),
                mailbox("watching"),
                mailbox("failing"),
            ],
            10,
        );
        let [connecting, watching, failing] = status.mailboxes() else {
            unreachable!()
        };
        let _ = connecting;
        watching.watching(true, 41);
        failing.watching(false, 7);
        failing.ended(
            "login failed: <bad> password".into(),
            Duration::from_secs(120),
        );

        let page = render(&status, SystemTime::now());
        let row = |name: &str| {
            page.lines()
                .find(|l| l.starts_with(&format!("<tr><td>{name}</td>")))
                .unwrap_or_else(|| panic!("no row for {name} in {page}"))
                .to_string()
        };
        let c = row("connecting");
        assert!(c.contains("connecting since"), "{c}");
        assert!(
            c.contains("<td>&ndash;</td><td>&ndash;</td><td>&ndash;</td></tr>"),
            "{c}"
        );

        let w = row("watching");
        assert!(w.contains(r#"<td class="ok">watching since "#), "{w}");
        assert!(w.contains("<td>IDLE</td>"), "{w}");
        assert!(w.ends_with("<td>41</td></tr>"), "{w}");
        assert!(
            w.contains("alerts@example.com@imap.example.com</td><td>INBOX</td>"),
            "{w}"
        );

        let f = row("failing");
        assert!(
            f.contains(r#"<td class="fail">login failed: &lt;bad&gt; password &mdash; retry in "#),
            "{f}"
        );
        assert!(f.contains("<td>polling</td>"), "{f}");
        assert!(f.ends_with("<td>7</td></tr>"), "{f}");
    }

    #[test]
    fn the_page_escapes_names_from_the_configuration() {
        let status = Status::new(&[mailbox("<script>")], 10);
        let page = render(&status, SystemTime::now());
        assert!(page.contains("<tr><td>&lt;script&gt;</td>"));
        assert!(!page.contains("<script>"));
    }

    #[test]
    fn a_retry_that_is_due_reads_retrying_now() {
        let status = Status::new(&[mailbox("m")], 10);
        status.mailboxes()[0].ended("IDLE timed out".into(), Duration::ZERO);
        let page = render(&status, SystemTime::now() + Duration::from_secs(1));
        assert!(
            page.contains("IDLE timed out &mdash; retrying now"),
            "{page}"
        );
    }

    #[test]
    fn the_page_lists_recent_notifications_with_each_notifier_result() {
        let status = Status::new(&[mailbox("alerts")], 10);
        let sent_at = SystemTime::now();
        status.history().push(Notification {
            at: sent_at,
            mailbox: "alerts".into(),
            uid_validity: 1,
            uid: 17,
            from: "wordpress@example.com".into(),
            subject: "Wordfence <alert>".into(),
            results: vec![
                NotifierResult {
                    notifier: "slack".into(),
                    rule: "wordfence".into(),
                    error: None,
                },
                NotifierResult {
                    notifier: "discord".into(),
                    rule: "wordfence".into(),
                    error: Some("HTTP 404: <unknown webhook>".into()),
                },
            ],
        });

        let page = render(&status, sent_at + Duration::from_secs(5));
        assert!(page.contains("The last 10 are kept"), "{page}");
        let row = page
            .lines()
            .find(|l| l.contains("<td>17</td>"))
            .unwrap_or_else(|| panic!("no notification row in {page}"));
        assert!(
            row.contains("(5 s ago)</td><td>alerts</td><td>17</td>"),
            "{row}"
        );
        assert!(
            row.contains("<td>wordpress@example.com</td><td>Wordfence &lt;alert&gt;</td>"),
            "{row}"
        );
        assert!(
            row.contains(r#"<div>slack <span class="muted">(rule wordfence)</span>: <span class="ok">sent</span></div>"#),
            "{row}"
        );
        assert!(
            row.contains(r#"<span class="fail">failed: HTTP 404: &lt;unknown webhook&gt;</span>"#),
            "{row}"
        );
    }

    #[test]
    fn the_page_says_when_nothing_was_sent_yet() {
        let page = render(&Status::new(&[mailbox("alerts")], 10), SystemTime::now());
        assert!(page.contains("<h2>Recent notifications</h2>"));
        assert!(page.contains("None since the start."));
    }

    #[tokio::test]
    async fn the_page_is_served_at_the_root() {
        let addr = start().await;
        let response = client()
            .get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert!(
            response.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        let body = response.text().await.unwrap();
        assert!(body.contains("<tr><td>alerts</td>"), "{body}");
        assert!(body.contains(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
    }

    #[test]
    fn local_address_maps_unspecified_addresses_to_loopback() {
        let cases = [
            ("0.0.0.0:7878", "127.0.0.1:7878"),
            ("[::]:7878", "[::1]:7878"),
            ("127.0.0.1:7878", "127.0.0.1:7878"),
            ("192.0.2.1:80", "192.0.2.1:80"),
        ];
        for (listen, want) in cases {
            assert_eq!(local_address(listen.parse().unwrap()).to_string(), want);
        }
    }

    #[tokio::test]
    async fn healthz_answers_ok() {
        let addr = start().await;
        let response = client()
            .get(format!("http://{addr}/healthz"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.text().await.unwrap(), "ok\n");
    }

    #[tokio::test]
    async fn healthcheck_succeeds_against_a_running_listener() {
        let addr = start().await;
        healthcheck(addr, HEALTHCHECK_TIMEOUT).await.unwrap();
    }

    #[tokio::test]
    async fn healthcheck_reaches_a_listener_on_the_unspecified_address() {
        let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(serve(listener, status()));
        healthcheck(SocketAddr::from(([0, 0, 0, 0], port)), HEALTHCHECK_TIMEOUT)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn healthcheck_fails_when_nothing_listens() {
        // Bind and drop to get a port nobody listens on
        let addr = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap();
        let err = healthcheck(addr, HEALTHCHECK_TIMEOUT).await.unwrap_err();
        assert!(matches!(err, HealthError::Unreachable { .. }), "{err}");
        assert!(err.to_string().contains(&addr.to_string()), "{err}");
    }

    #[tokio::test]
    async fn healthcheck_fails_on_another_status() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/healthz",
            get(|| async { axum::http::StatusCode::SERVICE_UNAVAILABLE }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await });
        let err = healthcheck(addr, HEALTHCHECK_TIMEOUT).await.unwrap_err();
        assert!(
            matches!(err, HealthError::Status { status: 503, .. }),
            "{err}"
        );
    }
}
