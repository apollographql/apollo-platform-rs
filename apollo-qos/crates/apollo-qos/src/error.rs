use apollo_errors::Error;
use apollo_errors::miette;

// We'll have to manually build an error response in the rate limit layer,
// because we need to specify headers (unsupported by ErrorLayer). The
// response format will be hardcoded for now `.to_json()` but can be negotiated
// in the future when apollo-errors adds support.
#[derive(Debug, Error, miette::Diagnostic)]
#[non_exhaustive]
pub(crate) enum QosError {
    #[error("Your request was rate limited")]
    #[diagnostic(code(qos::rate_limited))]
    #[http_status(429)]
    RateLimited {
        #[http_header("Retry-After")]
        retry_after: u64,
    },

    #[error("Missing rate limit key in request extensions")]
    #[diagnostic(code(qos::rate_limit_unkeyed))]
    #[http_status(500)]
    RateLimitKeyMissing,

    #[error("Service unavailable")]
    #[diagnostic(code(qos::overloaded))]
    #[http_status(503)]
    Overloaded,

    #[error("Service unavailable")]
    #[diagnostic(code(qos::circuit_open))]
    #[http_status(503)]
    CircuitOpen {
        #[http_header("Retry-After")]
        retry_after: u64,
    },

    #[error("Request body too large")]
    #[diagnostic(code(qos::body_too_large))]
    #[http_status(413)]
    BodyTooLarge,
}
