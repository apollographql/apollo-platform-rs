//! Response future that records each call's outcome against the circuit.

use std::sync::{Arc, Mutex};
use std::task::{Poll, ready};

use tokio::time::Instant;
use tower::BoxError;

use super::instruments::{Instruments, StateChange};
use super::state::{Circuit, Origin, lock};
use super::{ClassifyResponse, Outcome};

pin_project_lite::pin_project! {
    /// Future returned by [`CircuitBreakerService`](super::CircuitBreakerService).
    pub struct ResponseFuture<C, F> {
        #[pin]
        inner: crate::response::ResponseFuture<F>,
        // Transition taken while admitting this request. The span covering the request is
        // only opened on first poll, so the event has to wait until then.
        state_change: Option<StateChange>,
        // Owned by the future so that dropping the future drops this too, which is how a
        // dropped probe releases its permit.
        recorder: Option<OutcomeRecorder<C>>,
    }
}

impl<C, F> ResponseFuture<C, F> {
    /// Complete the inner future and record how it turns out.
    pub(super) fn recorded(
        fut: F,
        circuit: Arc<Mutex<Circuit>>,
        instruments: Arc<Instruments>,
        classifier: C,
        origin: Origin,
        state_change: Option<StateChange>,
    ) -> Self {
        Self {
            inner: crate::response::ResponseFuture::inner(fut),
            state_change,
            recorder: Some(OutcomeRecorder {
                circuit,
                instruments,
                classifier,
                origin,
                completed: false,
            }),
        }
    }

    /// Complete the inner future without recording how it turns out.
    pub(super) fn forwarded(fut: F, state_change: Option<StateChange>) -> Self {
        Self {
            inner: crate::response::ResponseFuture::inner(fut),
            state_change,
            recorder: None,
        }
    }

    /// Fail immediately without touching the inner service or the circuit.
    pub(super) fn rejected(error: BoxError, state_change: Option<StateChange>) -> Self {
        Self {
            inner: crate::response::ResponseFuture::error(error),
            state_change,
            recorder: None,
        }
    }
}

impl<C, F, R, E> Future for ResponseFuture<C, F>
where
    F: Future<Output = Result<R, E>>,
    E: Into<BoxError>,
    C: ClassifyResponse<R>,
{
    type Output = Result<R, BoxError>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        if let Some(state_change) = this.state_change.take() {
            state_change.record_on_current_span();
        }
        let result = ready!(this.inner.poll(cx));
        Poll::Ready(match this.recorder {
            Some(recorder) => recorder.record(result),
            None => result,
        })
    }
}

/// Reports one call's outcome to the circuit, exactly once.
struct OutcomeRecorder<C> {
    circuit: Arc<Mutex<Circuit>>,
    /// The instruments of the layer the request came through, which report any transition
    /// its outcome causes.
    instruments: Arc<Instruments>,
    classifier: C,
    /// Where the request was admitted. An outcome reported after the circuit has moved on
    /// from that epoch or trial is discarded.
    origin: Origin,
    completed: bool,
}

impl<C> OutcomeRecorder<C> {
    /// Record the outcome and hand the result back untouched.
    ///
    /// A tower `Err` is always a failure; the classifier decides what an `Ok` response counts
    /// as. An ignored response records nothing, exactly like a dropped request.
    fn record<R>(&mut self, result: Result<R, BoxError>) -> Result<R, BoxError>
    where
        C: ClassifyResponse<R>,
    {
        self.completed = true;
        let outcome = match &result {
            Ok(response) => self.classifier.classify(response),
            Err(_) => Outcome::Failure,
        };
        let state_change = {
            let mut circuit = lock(&self.circuit);
            match outcome {
                Outcome::Failure => circuit.record_failure(Instant::now(), self.origin),
                Outcome::Success => circuit.record_success(Instant::now(), self.origin),
                Outcome::Ignored => circuit.release(self.origin),
            }
            let mode = circuit.mode();
            circuit
                .take_transition()
                .map(|transition| self.instruments.record_transition(transition, mode))
        };
        if let Some(state_change) = state_change {
            state_change.record_on_current_span();
        }
        result
    }
}

impl<C> Drop for OutcomeRecorder<C> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        // A drop is not an outcome: a client disconnect says nothing about the dependency,
        // and a timeout that should count belongs inside this layer, where it completes as
        // an error. The one effect is releasing a half-open trial this request was holding,
        // which moves the circuit to no other state.
        lock(&self.circuit).release(self.origin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_breaker::parse_config as parse;
    use crate::circuit_breaker::state::{CircuitState, Permit};
    use std::time::Duration;

    /// A circuit that opened on one failure and has just admitted a probe, with that probe's
    /// origin and the time it was admitted.
    fn half_open_with_probe() -> (Arc<Mutex<Circuit>>, Origin, Instant) {
        let config = parse("consecutive_failures: 1").expect("valid config");
        let mut circuit = Circuit::new(&config);
        let opened = Instant::now();
        let Permit::Allowed(closed) = circuit.try_permit(opened) else {
            panic!("a new circuit is closed");
        };
        circuit.record_failure(opened, closed);
        let admitted = opened + *config.open_duration + Duration::from_secs(1);
        let Permit::Allowed(probe @ Origin::Trial(_)) = circuit.try_permit(admitted) else {
            panic!("the open duration has elapsed");
        };
        (Arc::new(Mutex::new(circuit)), probe, admitted)
    }

    #[test]
    fn ignored_probe_reporting_late_does_not_decide_the_next_trial() {
        let (circuit, probe, admitted) = half_open_with_probe();
        let mut recorder = OutcomeRecorder {
            circuit: Arc::clone(&circuit),
            instruments: Arc::new(Instruments::new(
                "test",
                CircuitState::HalfOpen,
                crate::circuit_breaker::Mode::Enforce,
            )),
            classifier: |_: &()| Outcome::Ignored,
            origin: probe,
            completed: false,
        };
        recorder
            .record(Ok(()))
            .expect("the response is handed back");
        drop(recorder);

        let mut circuit = lock(&circuit);
        assert_eq!(circuit.state(), CircuitState::HalfOpen);
        let Permit::Allowed(next @ Origin::Trial(_)) = circuit.try_permit(admitted) else {
            panic!("the ignored probe released its permit to the next request");
        };

        // Anything reported later under the ignored probe's permit is stale.
        circuit.record_success(admitted, probe);
        circuit.record_failure(admitted, probe);
        assert_eq!(circuit.state(), CircuitState::HalfOpen);

        // The new probe alone decides.
        circuit.record_success(admitted, next);
        assert_eq!(circuit.state(), CircuitState::Closed);
    }
}
