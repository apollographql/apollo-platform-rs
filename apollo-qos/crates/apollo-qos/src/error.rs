use apollo_errors::Error;
use apollo_errors::miette;

/// The diagnostic code of [`QosError::RateLimited`].
pub(crate) const RATE_LIMITED_CODE: &str = "qos::rate_limited";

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

    #[error("Request body too large")]
    #[diagnostic(code(qos::body_too_large))]
    #[http_status(413)]
    BodyTooLarge,

    #[error("Request body read timed out")]
    #[diagnostic(code(qos::request_body_timeout))]
    #[http_status(408)]
    RequestBodyTimeout,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limited_code_is_the_code_of_the_rejection() {
        let error = QosError::RateLimited { retry_after: 1 };
        let code = miette::Diagnostic::code(&error).expect("a diagnostic code");
        assert_eq!(code.to_string(), RATE_LIMITED_CODE);
    }
}
