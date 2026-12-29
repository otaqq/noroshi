//! TLS client configuration of the [`Sender`](crate::Sender), for
//! applications that open other TLS connections the same way (the watcher's IMAP).

use std::sync::Arc;

/// rustls with the `ring` provider, trusting the Mozilla roots compiled into
/// the binary (`webpki-roots`), so no CA bundle is needed on the host.
pub fn client_config() -> Result<rustls::ClientConfig, rustls::Error> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth())
}
