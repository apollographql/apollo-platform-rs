use tower::BoxError;

/// Errors produced by the HTTP client.
#[derive(Debug, thiserror::Error)]
pub enum HttpClientError {
    /// The HTTP client could not be constructed.
    #[error("failed to build HTTP client: {0}")]
    Build(BoxError),

    /// The request URI could not be constructed from its components.
    #[error("invalid request URI: {0}")]
    InvalidUri(http::Error),

    /// The connection timed out before being established.
    #[error("connection timed out")]
    ConnectionTimeout,

    /// A TCP or TLS transport error.
    #[error("transport error: {0}")]
    Transport(BoxError),

    /// The HTTP/1.1 or HTTP/2 handshake failed.
    #[error("HTTP handshake failed: {0}")]
    Handshake(#[source] hyper::Error),

    /// Sending or receiving the HTTP request failed.
    #[error("HTTP request failed: {0}")]
    Request(#[source] hyper::Error),
}
