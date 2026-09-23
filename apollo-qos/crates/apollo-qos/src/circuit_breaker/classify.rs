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
    use crate::rate_limit::Decision;
    use crate::rate_limit::store::StoreError;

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

    /// Counts a rate-limit store response as a failure when the store could not answer any of
    /// its checks.
    ///
    /// Returned by [`any_store_error`].
    #[derive(Clone, Copy, Debug)]
    pub struct AnyStoreError {
        _private: (),
    }

    impl ClassifyFailure<Vec<Result<Decision, StoreError>>> for AnyStoreError {
        fn is_failure(&self, response: &Vec<Result<Decision, StoreError>>) -> bool {
            response.iter().any(Result::is_err)
        }
    }

    /// Returns a classifier that records any 5xx response as a failure.
    ///
    /// A superset of [`errors_only`]: tower errors still count.
    pub fn http_server_errors() -> HttpServerErrors {
        HttpServerErrors { _private: () }
    }

    /// Returns a classifier for a circuit around a rate-limit store.
    ///
    /// A response counts as a failure when any of its checks is a [`StoreError`]. Quota
    /// rejections are answers from a healthy store and never count. Place the circuit around the
    /// check service and give the result to
    /// [`RateLimitLayer`](crate::rate_limit::layer::RateLimitLayer); while the circuit is open,
    /// every global limit applies its unavailable policy without contacting the store.
    ///
    /// # Example
    ///
    /// ```rust
    /// use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
    /// use apollo_qos::rate_limit::store::NoStore;
    /// use tower::Layer as _;
    ///
    /// // Open on the first failed check.
    /// let config: CircuitBreakerConfig =
    ///     apollo_configuration::parse_yaml("consecutive_failures: 1", &Default::default())
    ///         .expect("it's valid yaml");
    ///
    /// // Stands in for a `RedisGlobalCheck`.
    /// let checks = NoStore;
    /// let store = CircuitBreakerLayer::new("rate-limit-store", config, classifiers::any_store_error())
    ///     .layer(checks);
    /// ```
    pub fn any_store_error() -> AnyStoreError {
        AnyStoreError { _private: () }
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
    fn any_store_error_flags_only_unanswered_checks() {
        use crate::rate_limit::Decision;
        use crate::rate_limit::QuotaSnapshot;
        use crate::rate_limit::store::ProtocolError;
        use std::time::Duration;

        let quota = QuotaSnapshot {
            remaining: 0,
            reset_after: Duration::from_secs(1),
        };
        let admitted = || Ok(Decision::Admitted { quota });
        let rejected = || {
            Ok(Decision::Rejected {
                quota,
                retry_after: Duration::from_secs(1),
            })
        };
        let failed = || Err(ProtocolError::ReplyShape.into());
        let c = classifiers::any_store_error();

        assert!(!c.is_failure(&vec![admitted(), rejected()]));
        assert!(!c.is_failure(&vec![rejected(), rejected()]));
        assert!(c.is_failure(&vec![admitted(), failed()]));
        assert!(c.is_failure(&vec![failed(), rejected()]));
    }

    #[test]
    fn closures_are_classifiers() {
        let c = |res: &Response<()>| res.status() == 418;
        assert!(c.is_failure(&response(418)));
        assert!(!c.is_failure(&response(500)));
    }
}
