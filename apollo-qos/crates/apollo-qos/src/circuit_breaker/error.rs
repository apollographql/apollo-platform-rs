//! The error an open circuit raises.

use std::time::Duration;

use apollo_errors::Error;
use apollo_errors::miette;

/// Error raised by an open circuit: the request was turned away, and the inner service was not called.
///
/// Use [`is_circuit_open`](crate::circuit_breaker::is_circuit_open) to identify if a [`tower::BoxError`] contains
/// an open-circuit error.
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

    /// How long until the circuit next admits a request as a trial of recovery.
    ///
    /// One second while every trial is outstanding, since a trial can report at any moment.
    ///
    /// Rounded to whole seconds, because that is the resolution of the `Retry-After` header this
    /// error carries.
    pub fn retry_after(&self) -> Duration {
        Duration::from_secs(self.retry_after)
    }
}
