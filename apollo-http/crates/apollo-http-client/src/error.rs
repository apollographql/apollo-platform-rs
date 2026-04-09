use tower::BoxError;

/// Errors produced by the HTTP client.
#[derive(Debug, thiserror::Error)]
pub enum HttpClientError {
    /// The HTTP client could not be constructed.
    #[error("failed to build HTTP client: {0}")]
    Build(BoxError),

    /// An HTTP request failed.
    #[error("HTTP request failed: {0}")]
    Request(BoxError),
}
