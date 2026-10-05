//! Decides how each response counts against the circuit.

use http::Response;

/// What a response the inner service considered successful says about the dependency.
///
/// Returned by [`ClassifyFailure::classify`]. A tower `Err` from the inner service is always
/// a failure and is never classified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The dependency failed. Counts towards opening the circuit, and reopens a half-open one.
    Failure,
    /// The dependency handled the request. Resets the consecutive-failure count, and closes a
    /// half-open circuit.
    Success,
    /// The response carries no evidence about the dependency's health, so the circuit records
    /// nothing for it, exactly as if the request had been dropped.
    ///
    /// A closed circuit adds no sample to its failure rate and leaves its consecutive-failure
    /// count alone. A half-open circuit stays half-open and hands the probe to the next
    /// request.
    ///
    /// Use it only when the dependency did not decide the response, for example when the
    /// client aborted a request body part way, or a cache or local policy answered without
    /// reaching the dependency. Never use it to hide a dependency failure: the circuit could
    /// then no longer protect callers from it.
    Ignored,
}

/// Decides how a response the inner service considered successful counts against the circuit:
/// as a failure, a success, or, with [`Outcome::Ignored`], not at all.
///
/// A tower `Err` from the inner service always counts as a failure; this trait only governs
/// the `Ok` case. Any `Fn(&Res) -> bool` implements it, with `true` meaning a failure, so a
/// closure works anywhere a classifier is expected:
///
/// ```rust
/// # use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer};
/// # let config = CircuitBreakerConfig::default();
/// let layer = CircuitBreakerLayer::new("upstream", config, |res: &http::Response<()>| {
///     res.status().is_server_error()
/// });
/// ```
///
/// So does any `Fn(&Res) -> Outcome`, for when some responses should record nothing:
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
/// The circuit asks [`classify`](Self::classify), which by default turns
/// [`is_failure`](Self::is_failure) into [`Outcome::Failure`] or [`Outcome::Success`]. A
/// classifier that ignores some responses overrides `classify`.
///
/// See [`classifiers`](crate::circuit_breaker::classifiers) for ready-made implementations.
pub trait ClassifyFailure<Res> {
    /// Returns `true` when `response` should be recorded as a failure.
    fn is_failure(&self, response: &Res) -> bool;

    /// Returns how `response` counts against the circuit.
    ///
    /// The circuit calls only this method. A classifier that overrides it should still return
    /// `true` from [`is_failure`](Self::is_failure) exactly when this returns
    /// [`Outcome::Failure`].
    fn classify(&self, response: &Res) -> Outcome {
        self.is_failure(response).into()
    }
}

/// `true` is a failure, as [`ClassifyFailure::is_failure`] answers.
impl From<bool> for Outcome {
    fn from(is_failure: bool) -> Self {
        if is_failure {
            Outcome::Failure
        } else {
            Outcome::Success
        }
    }
}

impl<F, Res, O> ClassifyFailure<Res> for F
where
    F: Fn(&Res) -> O,
    O: Into<Outcome>,
{
    fn is_failure(&self, response: &Res) -> bool {
        self.classify(response) == Outcome::Failure
    }

    fn classify(&self, response: &Res) -> Outcome {
        self(response).into()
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

    #[test]
    fn failure_classifiers_answer_failure_or_success() {
        let c = classifiers::http_server_errors();
        assert_eq!(c.classify(&response(503)), Outcome::Failure);
        assert_eq!(c.classify(&response(200)), Outcome::Success);

        let c = |res: &Response<()>| res.status() == 418;
        assert_eq!(c.classify(&response(418)), Outcome::Failure);
        assert_eq!(c.classify(&response(500)), Outcome::Success);

        // A classifier type that implements only `is_failure`.
        struct Teapot;
        impl ClassifyFailure<Response<()>> for Teapot {
            fn is_failure(&self, response: &Response<()>) -> bool {
                response.status() == 418
            }
        }
        assert_eq!(Teapot.classify(&response(418)), Outcome::Failure);
        assert_eq!(Teapot.classify(&response(500)), Outcome::Success);
    }

    #[test]
    fn outcome_closures_are_classifiers() {
        let c = |res: &Response<()>| match res.status().as_u16() {
            499 => Outcome::Ignored,
            500.. => Outcome::Failure,
            _ => Outcome::Success,
        };
        assert_eq!(c.classify(&response(499)), Outcome::Ignored);
        assert_eq!(c.classify(&response(502)), Outcome::Failure);
        assert_eq!(c.classify(&response(200)), Outcome::Success);
        // Only a failure is a failure: an ignored response is not one.
        assert!(!c.is_failure(&response(499)));
        assert!(c.is_failure(&response(502)));
    }
}
