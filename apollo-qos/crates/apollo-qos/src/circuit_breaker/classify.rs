//! Decides which responses count as failures against the circuit.

use http::Response;

/// Decides whether a response the inner service considered successful should still count as a
/// failure against the circuit.
///
/// A tower `Err` from the inner service always counts as a failure; this trait only governs
/// the `Ok` case. Any `Fn(&Res) -> bool` implements it, so a closure works anywhere a
/// classifier is expected:
///
/// ```rust
/// # use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer};
/// # let rt = tokio::runtime::Runtime::new().expect("runtime");
/// # let _guard = rt.enter();
/// # let config = CircuitBreakerConfig::default();
/// let layer = CircuitBreakerLayer::new("upstream", config, |res: &http::Response<()>| {
///     res.status().is_server_error()
/// });
/// ```
///
/// See [`classifiers`](crate::circuit_breaker::classifiers) for ready-made implementations.
pub trait ClassifyFailure<Res> {
    /// Returns `true` when `response` should be recorded as a failure.
    fn is_failure(&self, response: &Res) -> bool;
}

impl<F, Res> ClassifyFailure<Res> for F
where
    F: Fn(&Res) -> bool,
{
    fn is_failure(&self, response: &Res) -> bool {
        self(response)
    }
}

/// Ready-made [`ClassifyFailure`] implementations.
///
/// # Example
///
/// ```rust
/// use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
///
/// # let rt = tokio::runtime::Runtime::new().expect("runtime");
/// # let _guard = rt.enter();
/// let config = CircuitBreakerConfig::default();
///
/// // Trip on 5xx responses as well as tower errors.
/// let _layer = CircuitBreakerLayer::new("upstream", config.clone(), classifiers::http_server_errors());
///
/// // Trip only on tower errors, whatever the response status.
/// let _layer = CircuitBreakerLayer::new("database", config, classifiers::errors_only());
/// ```
pub mod classifiers {
    use super::{ClassifyFailure, Response};

    /// Counts 5xx responses as failures.
    ///
    /// Returned by [`http_server_errors`].
    #[derive(Clone, Copy, Debug)]
    pub struct HttpServerErrors {
        _private: (),
    }

    impl<B> ClassifyFailure<Response<B>> for HttpServerErrors {
        fn is_failure(&self, response: &Response<B>) -> bool {
            response.status().is_server_error()
        }
    }

    /// Counts no response as a failure, leaving tower errors as the only trip signal.
    ///
    /// Returned by [`errors_only`].
    #[derive(Clone, Copy, Debug)]
    pub struct ErrorsOnly {
        _private: (),
    }

    impl<Res> ClassifyFailure<Res> for ErrorsOnly {
        fn is_failure(&self, _response: &Res) -> bool {
            false
        }
    }

    /// Returns a classifier that records any 5xx response as a failure.
    ///
    /// A superset of [`errors_only`]: tower errors still count.
    pub fn http_server_errors() -> HttpServerErrors {
        HttpServerErrors { _private: () }
    }

    /// Returns a classifier that records no response as a failure.
    ///
    /// Use this for services whose responses carry no status, or where only a transport-level
    /// error should trip the circuit.
    pub fn errors_only() -> ErrorsOnly {
        ErrorsOnly { _private: () }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: u16) -> Response<()> {
        Response::builder()
            .status(status)
            .body(())
            .expect("valid status")
    }

    #[test]
    fn http_server_errors_flags_only_5xx() {
        let c = classifiers::http_server_errors();
        assert!(c.is_failure(&response(500)));
        assert!(c.is_failure(&response(503)));
        assert!(!c.is_failure(&response(200)));
        assert!(!c.is_failure(&response(404)));
        assert!(!c.is_failure(&response(302)));
    }

    #[test]
    fn errors_only_flags_nothing() {
        let c = classifiers::errors_only();
        for status in [200u16, 404, 500, 503] {
            assert!(!c.is_failure(&response(status)));
        }
    }

    #[test]
    fn closures_are_classifiers() {
        let c = |res: &Response<()>| res.status() == 418;
        assert!(c.is_failure(&response(418)));
        assert!(!c.is_failure(&response(500)));
    }
}
