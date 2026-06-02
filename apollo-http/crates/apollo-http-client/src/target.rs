//! Server-attribute helpers for HTTP client telemetry.

use http::uri::Scheme;

use crate::protocol::{INVALID_SOCKET_PATH, PoolKey};

/// `server.address` for the request: URI host for TCP, socket path for UDS.
/// Falls back to a placeholder when a `unix://` authority cannot be
/// decoded (so the encoded form does not leak into metrics) or if we're
/// not on Unix.
pub(crate) fn address(key: &PoolKey) -> String {
    if key.scheme.as_str() == "unix" {
        #[cfg(unix)]
        return crate::protocol::unix::authority_to_str(&key.authority)
            .unwrap_or_else(|_| INVALID_SOCKET_PATH.to_owned());
        #[cfg(not(unix))]
        return INVALID_SOCKET_PATH.to_owned();
    }
    key.authority.host().to_owned()
}

/// `server.port` for the request: URI port or scheme default (443 for HTTPS,
/// 80 for HTTP), or `None` for transports without ports (e.g. UDS).
pub(crate) fn port(key: &PoolKey) -> Option<i64> {
    if key.scheme.as_str() == "unix" {
        return None;
    }
    let port = key
        .authority
        .port_u16()
        .map(i64::from)
        .unwrap_or_else(|| if key.scheme == Scheme::HTTPS { 443 } else { 80 });
    Some(port)
}
