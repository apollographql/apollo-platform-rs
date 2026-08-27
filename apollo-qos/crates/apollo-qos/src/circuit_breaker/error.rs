//! The error an open circuit raises.

use std::time::Duration;

use apollo_errors::Error;
use apollo_errors::miette;

/// The rejection an open circuit raises: the request was turned away, and the dependency it was
/// bound for was never asked.
///
/// It reaches the caller as a `BoxError`, indistinguishable by shape from a failure the dependency
/// itself produced — which is why it is a type of its own rather than a variant of an error every
/// layer in this crate shares. Recognise it with
/// [`is_circuit_open`](crate::circuit_breaker::is_circuit_open), which finds it however deep in a
/// source chain it sits, or downcast to it where the error came straight from
/// [`CircuitBreakerLayer`](crate::circuit_breaker::CircuitBreakerLayer).
///
/// Through apollo-errors it renders as `503 Service Unavailable` with a `Retry-After` header, so a
/// caller that only forwards the rejection needs nothing from this type: an [`ErrorLayer`] above
/// the circuit turns it into that response on its own.
///
/// [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
#[derive(Debug, Error, miette::Diagnostic)]
#[error("Service unavailable")]
#[diagnostic(code(qos::circuit_open))]
#[http_status(503)]
pub struct CircuitOpen {
    /// Whole seconds, which is what the `Retry-After` header takes. Read it as a [`Duration`]
    /// through [`CircuitOpen::retry_after`] rather than exposing the unit as public API.
    #[http_header("Retry-After")]
    retry_after: u64,
}

impl CircuitOpen {
    /// The rejection for a circuit that will next admit a request in `retry_after_secs`.
    pub(crate) fn new(retry_after_secs: u64) -> Self {
        Self {
            retry_after: retry_after_secs,
        }
    }

    /// How long until the circuit next admits a request — a single probe, whose outcome decides
    /// whether the circuit closes or stays open for another round.
    ///
    /// Rounded to whole seconds, because that is the resolution of the `Retry-After` header this
    /// error carries.
    pub fn retry_after(&self) -> Duration {
        Duration::from_secs(self.retry_after)
    }
}
