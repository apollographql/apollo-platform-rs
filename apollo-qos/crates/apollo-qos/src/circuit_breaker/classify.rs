//! Decides how each response counts against the circuit.

use http::Response;

/// What a response from the inner service says about the dependency.
///
/// Returned by [`ClassifyResponse::classify`]. A tower `Err` from the inner service is always
/// a failure and is never classified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The dependency failed. Counts towards opening the circuit, and towards reopening a
    /// half-open one.
    Failure,
    /// The dependency handled the request. Resets the consecutive-failure count, and counts
    /// towards closing a half-open circuit.
    Success,
    /// The response carries no evidence about the dependency's health, so the circuit records
    /// nothing for it, exactly as if the request had been dropped.
    ///
    /// A closed circuit adds no sample to its failure rate and leaves its consecutive-failure
    /// count alone. In a half-open circuit the trial frees its slot for the next request,
    /// without counting towards recovery.
    ///
    /// Use it only when the dependency did not decide the response, for example when the
    /// client aborted a request body part way, or a cache or local policy answered without
    /// reaching the dependency. Never use it to hide a dependency failure: the circuit could
    /// then no longer protect callers from it.
    Ignored,
}

/// Decides how a response from the inner service counts against the circuit.
///
/// A tower `Err` from the inner service always counts as a failure; this trait only governs
/// the `Ok` case. Any `Fn(&Res) -> Outcome` implements it, so a closure works anywhere a
/// classifier is expected:
///
/// ```rust
/// # use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, Outcome};
/// # let config = CircuitBreakerConfig::default();
/// # struct ClientAbortedUpload;
/// let layer = CircuitBreakerLayer::new("upstream", config, |res: &http::Response<()>| {
///     if res.extensions().get::<ClientAbortedUpload>().is_some() {
///         Outcome::Ignored
///     } else if res.status().is_server_error() {
///         Outcome::Failure
///     } else {
///         Outcome::Success
///     }
/// });
/// ```
///
/// See [`Outcome`] for what each answer does to the circuit, and
/// [`classifiers`](crate::circuit_breaker::classifiers) for ready-made implementations.
pub trait ClassifyResponse<Res> {
    /// Returns how `response` counts against the circuit.
    fn classify(&self, response: &Res) -> Outcome;
}

impl<F, Res> ClassifyResponse<Res> for F
where
    F: Fn(&Res) -> Outcome,
{
    fn classify(&self, response: &Res) -> Outcome {
        self(response)
    }
}

/// Ready-made [`ClassifyResponse`] implementations.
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
    use super::{ClassifyResponse, Outcome, Response};

    /// Counts 5xx responses as failures and every other response as a success.
    ///
    /// Returned by [`http_server_errors`].
    #[derive(Clone, Copy, Debug)]
    pub struct HttpServerErrors {
        _private: (),
    }

    impl<B> ClassifyResponse<Response<B>> for HttpServerErrors {
        fn classify(&self, response: &Response<B>) -> Outcome {
            if response.status().is_server_error() {
                Outcome::Failure
            } else {
                Outcome::Success
            }
        }
    }

    /// Counts every response as a success, leaving tower errors as the only trip signal.
    ///
    /// Returned by [`errors_only`].
    #[derive(Clone, Copy, Debug)]
    pub struct ErrorsOnly {
        _private: (),
    }

    impl<Res> ClassifyResponse<Res> for ErrorsOnly {
        fn classify(&self, _response: &Res) -> Outcome {
            Outcome::Success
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
        assert_eq!(c.classify(&response(500)), Outcome::Failure);
        assert_eq!(c.classify(&response(503)), Outcome::Failure);
        assert_eq!(c.classify(&response(200)), Outcome::Success);
        assert_eq!(c.classify(&response(404)), Outcome::Success);
        assert_eq!(c.classify(&response(302)), Outcome::Success);
    }

    #[test]
    fn errors_only_flags_nothing() {
        let c = classifiers::errors_only();
        for status in [200u16, 404, 500, 503] {
            assert_eq!(c.classify(&response(status)), Outcome::Success);
        }
    }

    #[test]
    fn closures_are_classifiers() {
        let c = |res: &Response<()>| match res.status().as_u16() {
            499 => Outcome::Ignored,
            500.. => Outcome::Failure,
            _ => Outcome::Success,
        };
        assert_eq!(c.classify(&response(499)), Outcome::Ignored);
        assert_eq!(c.classify(&response(502)), Outcome::Failure);
        assert_eq!(c.classify(&response(200)), Outcome::Success);
    }
}
