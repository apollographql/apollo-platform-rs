//! Response future that records each call's outcome against the circuit.

use std::sync::{Arc, Mutex};
use std::task::{Poll, ready};

use tokio::time::Instant;
use tower::BoxError;

use super::ClassifyFailure;
use super::state::{Circuit, Generation, StateChange, lock};

pin_project_lite::pin_project! {
    /// Future returned by [`CircuitBreakerService`](super::CircuitBreakerService).
    pub struct ResponseFuture<C, F> {
        #[pin]
        inner: crate::response::ResponseFuture<F>,
        // Transition taken while admitting this request. The span covering the request is
        // only opened on first poll, so the event has to wait until then.
        state_change: Option<StateChange>,
        // Deliberately not pinned: dropping the future must drop this too, so an abandoned
        // request still reports its outcome.
        recorder: Option<OutcomeRecorder<C>>,
    }
}

impl<C, F> ResponseFuture<C, F> {
    /// Complete the inner future and record how it turns out.
    pub(super) fn recorded(
        fut: F,
        circuit: Arc<Mutex<Circuit>>,
        classifier: C,
        generation: Generation,
        state_change: Option<StateChange>,
    ) -> Self {
        Self {
            inner: crate::response::ResponseFuture::inner(fut),
            state_change,
            recorder: Some(OutcomeRecorder {
                circuit,
                classifier,
                generation,
                completed: false,
            }),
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
    C: ClassifyFailure<R>,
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
    classifier: C,
    /// Generation the permit was issued in. If the circuit has opened since this request started,
    /// and a half-open probe is also underway, then completion of _this_ request should not
    /// close the circuit.
    generation: Generation,
    completed: bool,
}

impl<C> OutcomeRecorder<C> {
    /// Record the outcome and hand the result back untouched.
    ///
    /// A tower `Err` is always a failure; an `Ok` response is one only if the classifier
    /// says so.
    fn record<R>(&mut self, result: Result<R, BoxError>) -> Result<R, BoxError>
    where
        C: ClassifyFailure<R>,
    {
        self.completed = true;
        let failed = match &result {
            Ok(response) => self.classifier.is_failure(response),
            Err(_) => true,
        };
        let state_change = {
            let mut circuit = lock(&self.circuit);
            if failed {
                circuit.record_failure(Instant::now(), self.generation);
            } else {
                circuit.record_success(self.generation);
            }
            circuit.take_state_change()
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
        // A downstream that has stopped responding never returns an error of its own: an
        // outer timeout or a client disconnect drops the request instead, and that
        // cancellation is the only evidence the circuit gets. Counting it keeps a hung
        // dependency able to trip the circuit, and stops an abandoned probe leaving the
        // circuit in HalfOpen with no route back to Closed.
        let mut circuit = lock(&self.circuit);
        circuit.record_failure(Instant::now(), self.generation);
        // The request's span is not active while its future is being dropped, so attaching
        // the event here would land it on an unrelated span. Leave the transition to the
        // state metric and the transition counter.
        drop(circuit.take_state_change());
    }
}
