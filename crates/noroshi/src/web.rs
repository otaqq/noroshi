//! The watcher's HTTP listener (`[web]`): `/healthz` for health checks.
//!
//! The listener has no authentication; it binds to loopback by default.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use tokio::net::TcpListener;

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

/// The routes served on `[web] listen`.
pub fn router() -> Router {
    Router::new().route("/healthz", get(healthz))
}

/// `GET /healthz`: 200 while the process serves requests.
async fn healthz() -> &'static str {
    "ok\n"
}

/// Serves [`router`] on `listener` until the task is dropped.
pub async fn serve(listener: TcpListener) -> std::io::Result<()> {
    axum::serve(listener, router()).await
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

    async fn start() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener));
        addr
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
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(crate::tls::client_config().unwrap())
            .build()
            .unwrap();
        let response = client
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
        tokio::spawn(serve(listener));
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
