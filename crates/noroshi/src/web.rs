//! The watcher's HTTP listener (`[web]`): the status page at `/`, resending
//! a failed notification (`POST /resend/{id}`), `/healthz` for health checks,
//! and the page's icon at `/favicon.svg`.
//!
//! The listener has no authentication; it binds to loopback by default.
//! Cross-site POSTs are refused, so another web page open in the same browser
//! cannot trigger a resend.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use tokio::net::TcpListener;

use crate::resend::Resender;
use crate::status::{Connection, Resend, Status};
use crate::watch::Connector;

/// The icon shared by noroshi's packages, served as the pages' favicon.
const FAVICON: &str = include_str!("../../../images/icon.svg");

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

/// What the pages read and act on.
pub struct App<C> {
    pub status: Arc<Status>,
    pub resender: Resender<C>,
}

/// The routes served on `[web] listen`.
pub fn router<C: Connector + 'static>(app: Arc<App<C>>) -> Router {
    Router::new()
        .route("/", get(page::<C>))
        .route("/resend/{id}", post(resend::<C>))
        .route("/healthz", get(healthz))
        .route("/favicon.svg", get(favicon))
        .with_state(app)
}

/// `GET /`: the status page.
async fn page<C: Connector + 'static>(State(app): State<Arc<App<C>>>) -> Html<String> {
    Html(render(&app.status, SystemTime::now()))
}

/// `POST /resend/{id}`: starts resending notification `id` and returns to the
/// page at once; the page shows it as running and, after a reload, the
/// outcome. The resend runs in a task of its own, so a client that goes away
/// does not cut it short.
async fn resend<C: Connector + 'static>(
    State(app): State<Arc<App<C>>>,
    Path(id): Path<u64>,
    headers: HeaderMap,
) -> Response {
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "cross-site request refused\n").into_response();
    }
    match app.resender.begin(id) {
        Ok(n) => {
            let app = app.clone();
            tokio::spawn(async move { app.resender.run(n).await });
        }
        // A stale page: the reloaded page shows why
        Err(refused) => tracing::debug!(id, reason = %refused, "resend not started"),
    }
    Redirect::to("/").into_response()
}

/// True unless the browser says the request comes from another site: by
/// `Sec-Fetch-Site` where sent, else by comparing `Origin` with `Host`.
/// Requests without either (curl, scripts) are allowed.
fn same_origin(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    if let Some(site) = text(header::HeaderName::from_static("sec-fetch-site")) {
        return matches!(site, "same-origin" | "none");
    }
    match (text(header::ORIGIN), text(header::HOST)) {
        (None, _) => true,
        (Some(origin), Some(host)) => origin
            .split_once("://")
            .is_some_and(|(_, origin_host)| origin_host == host),
        (Some(_), None) => false,
    }
}

/// `GET /healthz`: 200 while the process serves requests.
async fn healthz() -> &'static str {
    "ok\n"
}

/// `GET /favicon.svg`: [`FAVICON`].
async fn favicon() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "max-age=86400"),
        ],
        FAVICON,
    )
}

/// Serves [`router`] on `listener` until the task is dropped.
pub async fn serve<C: Connector + 'static>(
    listener: TcpListener,
    app: Arc<App<C>>,
) -> std::io::Result<()> {
    axum::serve(listener, router(app)).await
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
            Some(false) => &format!("polling every {} s", m.poll_interval.as_secs()),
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
    let config = status.config();
    let refused = config.refused.map_or(String::new(), |(at, error)| {
        format!(
            "\n<p class=\"fail lines\">The configuration file was read {} and not used; the one before it is still running.\n{}</p>",
            when(at, now),
            escape(&error)
        )
    });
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
            match &n.resend {
                Resend::Never => {}
                Resend::Running => results.push_str("<div class=\"muted\">resending&hellip;</div>"),
                Resend::Done { at, error: None } => {
                    let _ = write!(
                        results,
                        "<div class=\"muted\">resent {}</div>",
                        when(*at, now)
                    );
                }
                Resend::Done { at, error: Some(e) } => {
                    let _ = write!(
                        results,
                        "<div class=\"fail\">resend {}: {}</div>",
                        when(*at, now),
                        escape(e)
                    );
                }
            }
            if !n.delivered() && n.resend != Resend::Running {
                let _ = write!(
                    results,
                    "<form method=\"post\" action=\"/resend/{}\"><button>Resend to the failed notifiers</button></form>",
                    n.id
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
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<style>
body {{ font-family: system-ui, sans-serif; margin: 1.5rem; color: #222; background: #fff; }}
table {{ border-collapse: collapse; }}
th, td {{ text-align: left; padding: .3rem .8rem; border-bottom: 1px solid #ddd; vertical-align: top; }}
.ok {{ color: #1a7f37; }}
.fail {{ color: #cf222e; }}
.muted {{ color: #666; }}
.lines {{ white-space: pre-line; }}
form {{ margin: .3rem 0 0; }}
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
<p class="muted">Configuration loaded {loaded}.</p>{refused}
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
        loaded = when(config.loaded, now),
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
            noroshi_core::tls::client_config().map_err(|e| HealthError::Client(e.to_string()))?,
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
    use crate::config::{Config, Mailbox};
    use crate::dispatch::Dispatcher;
    use crate::live::Live;
    use crate::status::{Notification, NotifierResult};
    use crate::watch::TlsConnector;
    use noroshi_core::{RetryPolicy, Secret, Sender};

    fn mailbox(name: &str) -> Mailbox {
        Mailbox {
            name: name.into(),
            host: "imap.example.com".into(),
            port: 993,
            username: "alerts@example.com".into(),
            password: Secret::new("pw"),
            folder: "INBOX".into(),
            poll_interval: Duration::from_secs(60),
        }
    }

    fn status() -> Arc<Status> {
        Arc::new(Status::new(&[mailbox("alerts")], 10))
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .tls_backend_preconfigured(noroshi_core::tls::client_config().unwrap())
            .build()
            .unwrap()
    }

    /// An app whose resends reach no mailbox: none is configured.
    fn app(status: Arc<Status>) -> Arc<App<TlsConnector>> {
        let config = Config::from_toml_str("", |_| None).unwrap();
        let sender = Sender::new(RetryPolicy { delays: vec![] }).unwrap();
        Arc::new(App {
            resender: Resender::new(
                Arc::new(Live::new(Dispatcher::new(&config, sender), vec![])),
                Arc::new(TlsConnector::new().unwrap()),
                status.history().clone(),
                Duration::from_secs(5),
            ),
            status,
        })
    }

    async fn start_with(status: Arc<Status>) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener, app(status)));
        addr
    }

    fn failed_notification() -> Notification {
        Notification {
            id: 0,
            at: SystemTime::now(),
            mailbox: "alerts".into(),
            uid_validity: 1,
            uid: 17,
            from: "wordpress@example.com".into(),
            subject: "Wordfence alert".into(),
            results: vec![NotifierResult {
                notifier: "slack".into(),
                rule: "wordfence".into(),
                error: Some("HTTP 500".into()),
            }],
            delete: None,
            resend: Resend::Never,
        }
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
    fn the_page_shows_a_refused_configuration_until_one_is_loaded() {
        let status = Status::new(&[], 10);
        let page = || render(&status, SystemTime::now());
        assert!(page().contains("Configuration loaded "));
        assert!(!page().contains("not used"));
        status.config_refused("invalid configuration:\n  - <a>".into());
        assert!(page().contains("not used"));
        assert!(page().contains("invalid configuration:\n  - &lt;a&gt;</p>"));
        status.config_loaded();
        assert!(!page().contains("not used"));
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
        let listed = status.mailboxes();
        let [connecting, watching, failing] = listed.as_slice() else {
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
        assert!(f.contains("<td>polling every 60 s</td>"), "{f}");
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
            id: 0,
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
            delete: None,
            resend: Resend::Never,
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
    fn only_failed_notifications_get_a_resend_button() {
        let status = Status::new(&[mailbox("alerts")], 10);
        let mut sent = failed_notification();
        sent.uid = 1;
        sent.results[0].error = None;
        status.history().push(sent);
        status.history().push(failed_notification());

        let page = render(&status, SystemTime::now());
        let row = |uid: u32| {
            page.lines()
                .find(|l| l.contains(&format!("<td>{uid}</td>")))
                .unwrap()
                .to_string()
        };
        assert!(!row(1).contains("<form"), "{}", row(1));
        assert!(
            row(17).contains(r#"<form method="post" action="/resend/2"><button>"#),
            "{}",
            row(17)
        );
    }

    #[test]
    fn the_page_shows_a_running_or_finished_resend() {
        let status = Status::new(&[mailbox("alerts")], 10);
        let history = status.history();
        history.push(failed_notification());

        history.begin_resend(1).unwrap();
        let page = render(&status, SystemTime::now());
        assert!(page.contains("resending&hellip;"));
        assert!(!page.contains("<form"), "no second resend while one runs");

        history.finish_resend(
            1,
            vec![],
            Some("message UID 17 is no longer in the folder".into()),
        );
        let page = render(&status, SystemTime::now());
        assert!(page.contains(r#"<div class="fail">resend "#));
        assert!(page.contains("(0 s ago): message UID 17 is no longer in the folder</div>"));
        assert!(page.contains("<form"), "it can be tried again");

        history.begin_resend(1).unwrap();
        history.finish_resend(
            1,
            vec![NotifierResult {
                notifier: "slack".into(),
                rule: "wordfence".into(),
                error: None,
            }],
            None,
        );
        let page = render(&status, SystemTime::now());
        assert!(page.contains(r#"<div class="muted">resent "#));
        assert!(page.contains(r#"<span class="ok">sent</span>"#));
        assert!(!page.contains("<form"));
    }

    #[test]
    fn same_origin_trusts_the_browser_headers_and_allows_plain_clients() {
        let headers = |pairs: &[(&'static str, &'static str)]| {
            let mut h = HeaderMap::new();
            for (k, v) in pairs {
                h.insert(*k, v.parse().unwrap());
            }
            h
        };
        let cases: &[(&[(&str, &str)], bool)] = &[
            (&[], true),
            (&[("sec-fetch-site", "same-origin")], true),
            (&[("sec-fetch-site", "none")], true),
            (&[("sec-fetch-site", "cross-site")], false),
            (&[("sec-fetch-site", "same-site")], false),
            (
                &[
                    ("origin", "http://127.0.0.1:7878"),
                    ("host", "127.0.0.1:7878"),
                ],
                true,
            ),
            (
                &[
                    ("origin", "https://noroshi.example.com"),
                    ("host", "noroshi.example.com"),
                ],
                true,
            ),
            (
                &[
                    ("origin", "https://evil.example"),
                    ("host", "127.0.0.1:7878"),
                ],
                false,
            ),
            (&[("origin", "null"), ("host", "127.0.0.1:7878")], false),
            (&[("origin", "http://127.0.0.1:7878")], false),
        ];
        for (pairs, want) in cases {
            assert_eq!(same_origin(&headers(pairs)), *want, "{pairs:?}");
        }
    }

    #[tokio::test]
    async fn a_resend_returns_to_the_page_which_shows_the_outcome() {
        let status = status();
        status.history().push(failed_notification());
        let addr = start_with(status.clone()).await;
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(noroshi_core::tls::client_config().unwrap())
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();

        let response = client
            .post(format!("http://{addr}/resend/1"))
            .header("sec-fetch-site", "same-origin")
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 303);
        assert_eq!(response.headers()["location"], "/");
        // The app has no mailboxes, so the resend fails and says why
        for _ in 0..50 {
            if status.history().recent()[0].resend != Resend::Running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            matches!(
                &status.history().recent()[0].resend,
                Resend::Done { error: Some(e), .. } if e.contains("no longer configured")
            ),
            "{:?}",
            status.history().recent()[0].resend
        );
    }

    /// IMAP without TLS, for a local test server.
    struct PlainConnector;

    impl Connector for PlainConnector {
        type Stream = tokio::net::TcpStream;
        async fn connect(&self, host: &str, port: u16) -> std::io::Result<Self::Stream> {
            tokio::net::TcpStream::connect((host, port)).await
        }
    }

    #[tokio::test]
    async fn a_resend_goes_on_when_the_client_goes_away() {
        // A mailbox that accepts the connection but never greets: the resend
        // waits for the command timeout while the client gives up.
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = silent.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = silent.accept().await {
                held.push(socket);
            }
        });
        let status = Arc::new(Status::new(&[], 10));
        status.history().push(failed_notification());
        let config = Config::from_toml_str("", |_| None).unwrap();
        let app = Arc::new(App {
            resender: Resender::new(
                Arc::new(Live::new(
                    Dispatcher::new(
                        &config,
                        Sender::new(RetryPolicy { delays: vec![] }).unwrap(),
                    ),
                    vec![Mailbox {
                        name: "alerts".into(),
                        host: "127.0.0.1".into(),
                        port,
                        ..mailbox("alerts")
                    }],
                )),
                Arc::new(PlainConnector),
                status.history().clone(),
                Duration::from_millis(300),
            ),
            status: status.clone(),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener, app));

        let response = client()
            .post(format!("http://{addr}/resend/1"))
            .timeout(Duration::from_millis(100))
            .send()
            .await;
        // Answered at once, without waiting for the mailbox
        let response = response.unwrap();
        assert_eq!(
            response.status().as_u16(),
            200,
            "followed the redirect to the page"
        );
        drop(response);
        assert_eq!(status.history().recent()[0].resend, Resend::Running);

        for _ in 0..50 {
            if status.history().recent()[0].resend != Resend::Running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            matches!(
                &status.history().recent()[0].resend,
                Resend::Done { error: Some(e), .. } if e.contains("greeting timed out")
            ),
            "{:?}",
            status.history().recent()[0].resend
        );
    }

    #[tokio::test]
    async fn a_cross_site_resend_is_refused() {
        let status = status();
        status.history().push(failed_notification());
        let addr = start_with(status.clone()).await;

        let response = client()
            .post(format!("http://{addr}/resend/1"))
            .header("sec-fetch-site", "cross-site")
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 403);
        assert_eq!(status.history().recent()[0].resend, Resend::Never);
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
    async fn serves_the_shared_icon_as_the_favicon() {
        let addr = start().await;
        let response = client()
            .get(format!("http://{addr}/favicon.svg"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(
            response.headers()["content-type"].to_str().unwrap(),
            "image/svg+xml"
        );
        assert!(response.text().await.unwrap().starts_with("<svg"));

        let page = client()
            .get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(page.contains(r#"<link rel="icon" href="favicon.svg" type="image/svg+xml">"#));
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
        tokio::spawn(serve(listener, app(status())));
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
