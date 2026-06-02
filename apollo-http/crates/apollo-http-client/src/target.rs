//! Server-attribute helpers for HTTP client telemetry.
//!
//! Resolve `server.address` and `server.port` from a request's
//! `(scheme, authority)`. Both metric and span helpers record the same values
//! (`server.port` is Required on HTTP client metrics and spans).

use http::uri::{Authority, Scheme};

use crate::protocol::INVALID_SOCKET_PATH;

/// `server.address` for the request: URI host for TCP, decoded socket path
/// for UDS. Falls back to a placeholder when a `unix://` authority cannot be
/// decoded (or the build has no Unix decoder), so the raw hex authority
/// cannot reach metric attributes.
pub(crate) fn address(scheme: &Scheme, authority: &Authority) -> String {
    if scheme.as_str() == "unix" {
        #[cfg(unix)]
        return crate::protocol::unix::authority_to_str(authority)
            .unwrap_or_else(|_| INVALID_SOCKET_PATH.to_owned());
        #[cfg(not(unix))]
        return INVALID_SOCKET_PATH.to_owned();
    }
    authority.host().to_owned()
}

/// `server.port` for the request: URI port or scheme default (443 for HTTPS,
/// 80 for HTTP), or `None` for transports without ports (e.g. UDS).
pub(crate) fn port(scheme: &Scheme, authority: &Authority) -> Option<i64> {
    if scheme.as_str() == "unix" {
        return None;
    }
    let port = authority
        .port_u16()
        .map(i64::from)
        .unwrap_or_else(|| if *scheme == Scheme::HTTPS { 443 } else { 80 });
    Some(port)
}
