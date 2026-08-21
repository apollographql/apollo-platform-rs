use apollo_errors::Error;
use apollo_errors::miette;

/// Errors the QoS layers reject a request with.
///
/// Rendered into HTTP responses by [`ErrorLayer`](apollo_errors::tower_http::ErrorLayer). To
/// render your own response for one of them instead, find it on the failure you were handed and
/// leave every other error alone:
///
/// ```rust
/// use apollo_errors::find_in;
/// use apollo_qos::QosError;
///
/// fn handle(error: tower::BoxError) -> tower::BoxError {
///     match find_in::<QosError>(&*error) {
///         Some(QosError::Overloaded) => "the server is busy".into(),
///         Some(QosError::RateLimited { retry_after }) => {
///             format!("try again in {retry_after}s").into()
///         }
///         _ => error,
///     }
/// }
/// ```
///
/// Do not go by the status: several layers answer with the same one, and so can the service
/// they wrap.
///
/// `#[non_exhaustive]`, so match with a `_` arm as above.
#[derive(Debug, Error, miette::Diagnostic)]
#[non_exhaustive]
pub enum QosError {
    /// The caller has spent its rate limit allowance.
    #[error("Your request was rate limited")]
    #[diagnostic(code(qos::rate_limited))]
    #[http_status(429)]
    RateLimited {
        /// Whole seconds to wait before retrying, as sent in `Retry-After`.
        #[http_header("Retry-After")]
        retry_after: u64,
    },

    /// The rate limit layer ran without a key to count the request against.
    #[error("Missing rate limit key in request extensions")]
    #[diagnostic(code(qos::rate_limit_unkeyed))]
    #[http_status(500)]
    RateLimitKeyMissing,

    /// The concurrency limit is full, so the request was shed rather than queued.
    #[error("Service unavailable")]
    #[diagnostic(code(qos::overloaded))]
    #[http_status(503)]
    Overloaded,

    /// The request body is larger than the configured limit.
    #[error("Request body too large")]
    #[diagnostic(code(qos::body_too_large))]
    #[http_status(413)]
    BodyTooLarge,

    /// The request body did not arrive within the configured timeout.
    #[error("Request body read timed out")]
    #[diagnostic(code(qos::request_body_timeout))]
    #[http_status(408)]
    RequestBodyTimeout,
}
