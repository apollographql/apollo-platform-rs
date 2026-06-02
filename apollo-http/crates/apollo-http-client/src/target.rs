//! Server-attribute helpers for HTTP client telemetry.
//!
//! Resolve `server.address` and `server.port` from a request's
//! `(scheme, authority)`. Both metric and span helpers record the same values
//! (`server.port` is Required on HTTP client metrics and spans).

use http::uri::{Authority, Scheme};

/// `server.address` for the request: the URI host.
pub(crate) fn address(_scheme: &Scheme, authority: &Authority) -> String {
    authority.host().to_owned()
}

/// `server.port` for the request: URI port or scheme default (443 for HTTPS,
/// 80 for HTTP).
pub(crate) fn port(scheme: &Scheme, authority: &Authority) -> Option<i64> {
    let port = authority.port_u16().map(i64::from).unwrap_or_else(|| {
        if *scheme == Scheme::HTTPS { 443 } else { 80 }
    });
    Some(port)
}
