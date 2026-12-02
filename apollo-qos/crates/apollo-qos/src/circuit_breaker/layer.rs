//! Tower [`Layer`] and [`Service`] for circuit breaking.

use std::sync::{Arc, Mutex};
use std::task::Poll;

use apollo_opentelemetry::tower::TracedFuture;
use opentelemetry::KeyValue;
use tokio::time::Instant;
use tower::{BoxError, Layer, Service};

use super::error::{CircuitOpen, CircuitThrottled};
use super::future::ResponseFuture;
use super::instruments::Instruments;
use super::state::{Circuit, Permit, Spend, lock};
use super::{ChooseCallMode, CircuitBreaker, CircuitMode, ClassifyResponse, STATE};

const SPAN_NAME: &str = "apollo.qos.circuit_breaker";

/// Layer that applies circuit breaking to a service.
///
/// The [module docs](super#when-the-circuit-opens) explain when the circuit opens and how it
/// recovers, including the ramp.
///
/// With `mode: measure` the circuit opens, recovers and ramps just the same, but forwards the
/// requests it would have turned away instead. Their outcomes do not count towards opening or
/// closing the circuit. [`with_call_mode`](Self::with_call_mode) lets each call choose its own
/// mode from its request.
///
/// # Classification
///
/// A tower `Err` from the inner service is always a failure. For an `Ok` response the
/// classifier answers an [`Outcome`]: a failure, a success, or [`Outcome::Ignored`] for a
/// response that says nothing about the dependency's health. The caller receives the
/// response unchanged whatever the answer.
///
/// # Cancellation
///
/// Dropping a request before the inner service responds records no outcome: a client
/// disconnect says nothing about the dependency. A dropped recovery trial frees its slot for
/// the next request, with no further wait.
///
/// A service that is readied and then dropped without `call` hands back its ramp decision, so
/// the ramp's share counts only requests that reach `call`.
///
/// A timeout has to sit inside this layer to count. [`TimeoutLayer`] then completes with an
/// error, and an error is a failure. A timeout outside this layer drops the request instead.
///
/// # Observability
///
/// Every request opens one span and increments one counter. Filter by the constructor `name`
/// to attribute trace and metric data to a specific circuit.
///
/// The span and the requests counter carry the mode the request ran in, which is the
/// circuit's `mode` unless the layer chose another for that call. The state and transitions
/// metrics carry the circuit's `mode`.
///
/// ## Span
///
/// | Name | Attributes | Events |
/// |---|---|---|
/// | `apollo.qos.circuit_breaker` | `apollo.qos.circuit_breaker.name`, `apollo.qos.circuit_breaker.mode` (`enforce` or `measure`), `apollo.qos.circuit_breaker.state` (one of `closed`, `open`, `half_open`) | `apollo.qos.circuit_breaker.transition` |
///
/// The `transition` event fires on the span of the request that moved the circuit, carrying
/// `apollo.qos.circuit_breaker.transition.from` and `apollo.qos.circuit_breaker.transition.to`.
///
/// ## Metrics
///
/// | Name | Type | Unit | Labels |
/// |---|---|---|---|
/// | `apollo.qos.circuit_breaker.requests` | counter | `{request}` | `name`, `mode`, `status` (one of `accepted`, `rejected`, `probe`, `throttled`) |
/// | `apollo.qos.circuit_breaker.state` | up-down counter | `1` | `name`, `mode`, `state` |
/// | `apollo.qos.circuit_breaker.transitions` | counter | `{transition}` | `name`, `mode`, `transition.from`, `transition.to` |
///
/// Labels are suffixes of `apollo.qos.circuit_breaker.`, matching the span attributes.
/// `apollo.qos.circuit_breaker.state` reports `1` for the state the circuit is in and `0` for
/// the other two, so it stays at `1` under `state=open` for as long as the circuit sheds load.
/// Under `mode=measure`, `rejected` and `throttled` count requests that were forwarded, so an
/// alert on requests turned away, or on `state=open`, filters on `mode=enforce`.
///
/// Each layer reports through its own instruments. When several live layers share one
/// [`CircuitBreaker`], as while an old and a rebuilt service stack overlap, each reports the
/// circuit in its state series, and a layer only sees the transitions its own requests cause.
/// The state metric can therefore read above `1` while the stacks overlap. A layer can also show
/// a state the circuit has left, because a request through another layer moved it, until the
/// next request through the layer, which brings its reading up to date.
///
/// # Layer placement
///
/// In a [`ServiceBuilder`](tower::ServiceBuilder), layers listed first sit further out.
/// List [`ErrorLayer`] first so it stays outside this layer and renders an open circuit's
/// `503 Service Unavailable` as an HTTP response.
///
/// List this layer ahead of anything whose error means the dependency failed.
/// [`TimeoutLayer`] belongs inside the breaker, around the client.
///
/// Outbound client stacks — calls to a subgraph, database, or external API — are the
/// recommended use. There the circuit breaker sheds load from a dependency that is already
/// failing, and returns quickly instead of waiting on calls that are unlikely to succeed.
///
/// See the [module documentation](crate::circuit_breaker) for a worked example.
///
/// [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
/// [`Outcome`]: super::Outcome
/// [`Outcome::Ignored`]: super::Outcome::Ignored
/// [`TimeoutLayer`]: crate::timeout::TimeoutLayer
#[derive(Clone)]
pub struct CircuitBreakerLayer<C, M = CircuitMode> {
    circuit: Arc<Mutex<Circuit>>,
    instruments: Arc<Instruments>,
    classifier: C,
    call_mode: M,
    // Set by `with_call_mode`: any call may be forwarded, so every request readies the inner
    // service.
    readies_every_request: bool,
}

impl<C> CircuitBreakerLayer<C> {
    /// Create a circuit breaker layer.
    ///
    /// `name` tags metrics and spans — use a name that identifies the downstream service
    /// being protected, such as `"products"`, `"reviews"` or `"upstream"`.
    ///
    /// `circuit` is a [`CircuitBreakerConfig`](super::CircuitBreakerConfig), for a circuit that
    /// lives only as long as this layer and the services built from it, or a
    /// [`CircuitBreaker`] to keep the circuit across rebuilds of the service stack. All
    /// services built from this layer share the circuit.
    ///
    /// The layer takes its instruments from the global meter provider installed when it is
    /// built, and reports under `name`, starting from the state the circuit is in. After you
    /// install a new provider, build the stack again so a kept circuit reports through it.
    /// This layer's state series read `0` once it and every service built from it have been
    /// dropped, even while the circuit lives on in a [`CircuitBreaker`].
    ///
    /// `classifier` answers an [`Outcome`](super::Outcome) for each response from the inner
    /// service; a tower `Err` always counts as a failure. Pass
    /// [`classifiers::http_server_errors`](super::classifiers::http_server_errors) to trip on
    /// 5xx responses, [`classifiers::errors_only`](super::classifiers::errors_only) to trip
    /// only on errors, or any `Fn(&Response) -> Outcome`.
    pub fn new(name: &str, circuit: impl Into<CircuitBreaker>, classifier: C) -> Self {
        let circuit = circuit.into().into_shared();
        let (state, mode) = {
            let circuit = lock(&circuit);
            (circuit.state(), circuit.mode())
        };
        Self {
            circuit,
            instruments: Arc::new(Instruments::new(name, state, mode)),
            classifier,
            call_mode: CircuitMode::default(),
            readies_every_request: false,
        }
    }
}

impl<C, M> CircuitBreakerLayer<C, M> {
    /// Let each call choose whether the circuit enforces or only measures it.
    ///
    /// `chooser` sees each request and returns its [`Mode`](super::Mode), or `None` to follow
    /// the circuit's configured `mode`; any `Fn(&Request) -> Option<Mode>` works. A call that
    /// measures is forwarded where the circuit would reject or throttle it, and its outcome is
    /// not recorded. A call that enforces is refused there. The chooser runs once per call.
    ///
    /// Services built from the returned layer ready the inner service for every request, as
    /// a measuring circuit does, so that any call can be forwarded. An enforced call therefore
    /// waits for the inner service to be ready before it is refused.
    ///
    /// # Example
    ///
    /// ```rust
    /// use apollo_qos::circuit_breaker::{
    ///     CircuitBreaker, CircuitBreakerConfig, CircuitBreakerLayer, Mode, classifiers,
    /// };
    /// use http::Request;
    ///
    /// /// Marks a request whose call the circuit should measure rather than enforce.
    /// #[derive(Clone)]
    /// struct MeasureOnly;
    ///
    /// let circuit = CircuitBreaker::new(CircuitBreakerConfig::default());
    /// let layer = CircuitBreakerLayer::new("products", circuit, classifiers::http_server_errors())
    ///     .with_call_mode(|request: &Request<()>| {
    ///         request.extensions().get::<MeasureOnly>().map(|_| Mode::Measure)
    ///     });
    /// ```
    pub fn with_call_mode<M2>(self, chooser: M2) -> CircuitBreakerLayer<C, M2> {
        CircuitBreakerLayer {
            circuit: self.circuit,
            instruments: self.instruments,
            classifier: self.classifier,
            call_mode: chooser,
            readies_every_request: true,
        }
    }
}

impl<C: Clone, M: Clone, S> Layer<S> for CircuitBreakerLayer<C, M> {
    type Service = CircuitBreakerService<C, S, M>;

    fn layer(&self, inner: S) -> Self::Service {
        CircuitBreakerService {
            inner,
            circuit: Arc::clone(&self.circuit),
            instruments: Arc::clone(&self.instruments),
            classifier: self.classifier.clone(),
            call_mode: self.call_mode.clone(),
            readies_every_request: self.readies_every_request,
            readiness: Readiness::default(),
            ramp_spend: None,
        }
    }
}

/// What the last `poll_ready` established for the next `call`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Readiness {
    answer: Answer,
    /// The inner service is ready for one call; `call` must not reach it otherwise.
    inner_ready: bool,
}

/// What the circuit answered for the next `call`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Answer {
    /// The circuit would reject the request, or has not been asked yet.
    #[default]
    Rejected,
    Admitted,
    Throttled,
}

/// Service that applies a circuit breaker to each request, built by [`CircuitBreakerLayer`].
///
/// In enforce mode a refused request fails with `503 Service Unavailable`. In measure mode it is
/// forwarded, and its outcome is not recorded. Every request the circuit admits is passed to the
/// inner service, and its outcome is recorded against the circuit.
pub struct CircuitBreakerService<C, S, M = CircuitMode> {
    inner: S,
    circuit: Arc<Mutex<Circuit>>,
    instruments: Arc<Instruments>,
    classifier: C,
    call_mode: M,
    readies_every_request: bool,
    readiness: Readiness,
    // The ramp decision behind `readiness`, held until `call` counts it. A service dropped
    // without `call` hands it back, so the ramp's share counts calls, not readied services.
    ramp_spend: Option<Spend>,
}

impl<C, S, M> Drop for CircuitBreakerService<C, S, M> {
    fn drop(&mut self) {
        if self.ramp_spend.is_some() {
            refund_ramp(&mut self.ramp_spend, &mut lock(&self.circuit));
        }
    }
}

/// Hand back a ramp decision that will not reach `call`, if there is one.
fn refund_ramp(spend: &mut Option<Spend>, circuit: &mut Circuit) {
    if let Some(spend) = spend.take() {
        circuit.refund_ramp(spend);
    }
}

impl<C: Clone, S: Clone, M: Clone> Clone for CircuitBreakerService<C, S, M> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            circuit: Arc::clone(&self.circuit),
            instruments: Arc::clone(&self.instruments),
            classifier: self.classifier.clone(),
            call_mode: self.call_mode.clone(),
            readies_every_request: self.readies_every_request,
            readiness: Readiness::default(),
            ramp_spend: None,
        }
    }
}

impl<C, S, M, Req> Service<Req> for CircuitBreakerService<C, S, M>
where
    C: ClassifyResponse<S::Response> + Clone,
    M: ChooseCallMode<Req>,
    S: Service<Req>,
    S::Error: Into<BoxError>,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = TracedFuture<ResponseFuture<C, S::Future>>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        // Skip acquiring inner-service readiness when the circuit would fast-fail the
        // request anyway. Inner services backed by a semaphore (e.g. ConcurrencyLimit)
        // issue a permit in poll_ready and expect one paired call(), and a request the
        // circuit rejects never reaches them.
        //
        // The circuit may recover between here and `call`, so `call` rejects unless the
        // inner service is ready rather than dispatching to an inner service that never became
        // ready — the pairing the Tower contract requires, and which services like
        // ConcurrencyLimit panic on when it is broken.
        //
        // A measuring circuit, or a layer whose calls choose their mode, may forward any
        // request, so it always readies the inner service.
        {
            let now = Instant::now();
            let mut circuit = lock(&self.circuit);
            let readies_every_request = self.readies_every_request || circuit.measures();
            if circuit.would_reject(now) {
                // The request will be rejected, so an earlier ramp decision does not count.
                refund_ramp(&mut self.ramp_spend, &mut circuit);
                self.readiness = Readiness::default();
                if !readies_every_request {
                    return Poll::Ready(Ok(()));
                }
            } else if self.readiness.answer != Answer::Admitted {
                // An admission holds until `call`, so polling again for the same request does
                // not spend more of the ramp's share or throttle an inner service already
                // readied. A throttled request asks again, in place of its earlier answer.
                refund_ramp(&mut self.ramp_spend, &mut circuit);
                let (admitted, spend) = circuit.ramp_admits(now);
                self.ramp_spend = spend;
                self.readiness.answer = if admitted {
                    Answer::Admitted
                } else {
                    Answer::Throttled
                };
                if !admitted && !readies_every_request {
                    self.readiness.inner_ready = false;
                    return Poll::Ready(Ok(()));
                }
            }
        }
        self.readiness.inner_ready = false;
        match self.inner.poll_ready(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(())) => {
                self.readiness.inner_ready = true;
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(err)) => {
                if self.ramp_spend.is_some() {
                    refund_ramp(&mut self.ramp_spend, &mut lock(&self.circuit));
                }
                self.readiness = Readiness::default();
                Poll::Ready(Err(err.into()))
            }
        }
    }

    fn call(&mut self, req: Req) -> Self::Future {
        // The chooser is caller code, so run it before taking the circuit's lock.
        let chosen_mode = self.call_mode.call_mode(&req);
        let now = Instant::now();
        let readiness = std::mem::take(&mut self.readiness);
        let (permit, state_str, state_change, mode) = {
            let mut circuit = lock(&self.circuit);
            let permit = match readiness.answer {
                Answer::Admitted if readiness.inner_ready => {
                    // An admission from before the current ramp started, such as one readied
                    // before the circuit last opened, asks that ramp again.
                    let (admitted, spend) = circuit.readmit(self.ramp_spend.take(), now);
                    self.ramp_spend = spend;
                    if admitted {
                        circuit.try_permit(now)
                    } else {
                        circuit.throttle(now)
                    }
                }
                // The inner service was never readied, so this request cannot be sent even if
                // the ramp has ended since.
                Answer::Throttled => circuit.throttle(now),
                Answer::Rejected | Answer::Admitted => circuit.reject(now),
            };
            // The state and transitions metrics follow the circuit's mode; the request's own
            // mode, which a call may choose, is only for the counter, the span and the permit.
            let circuit_mode = circuit.mode();
            let state_change = circuit
                .take_transition()
                .map(|transition| self.instruments.record_transition(transition, circuit_mode));
            // A request the circuit turns away here, as when the last trial slot filled after
            // readiness, spends none of the ramp's share, whatever the mode; any other request
            // reached `call`, so it counts. The mode is applied after, so a measuring circuit
            // spends exactly what an enforcing one would.
            if matches!(permit, Permit::Rejected { .. }) {
                refund_ramp(&mut self.ramp_spend, &mut circuit);
            }
            self.ramp_spend = None;
            let (permit, mode) =
                permit.apply_mode(chosen_mode.unwrap_or(circuit_mode), readiness.inner_ready);
            let state = circuit.state();
            self.instruments.show_state(state, circuit_mode);
            (permit, state.as_str(), state_change, mode)
        };

        let counter = self.instruments.requests();
        counter.record(&permit, mode);

        let response = match permit {
            Permit::Rejected { retry_after_secs } => {
                ResponseFuture::rejected(CircuitOpen::new(retry_after_secs).into(), state_change)
            }
            Permit::Throttled => {
                ResponseFuture::rejected(CircuitThrottled::new().into(), state_change)
            }
            // Closed requests and trials both reach the inner service and have their outcome
            // recorded; the counter separates them by origin, under "accepted" and "probe".
            Permit::Allowed(origin) => ResponseFuture::recorded(
                self.inner.call(req),
                Arc::clone(&self.circuit),
                Arc::clone(&self.instruments),
                self.classifier.clone(),
                origin,
                state_change,
            ),
            Permit::WouldReject | Permit::WouldThrottle => {
                ResponseFuture::forwarded(self.inner.call(req), state_change)
            }
        };

        counter.instrument(
            response,
            SPAN_NAME,
            mode,
            std::iter::once(KeyValue::new(STATE, state_str)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_breaker::is_circuit_open;
    use crate::circuit_breaker::parse_config as parse;
    use crate::circuit_breaker::{CircuitState, Mode, Outcome, classifiers};
    use crate::error::QosError;
    use apollo_errors::HeapErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};
    use futures::FutureExt as _;
    use http::{Request, Response, StatusCode, header};
    use indoc::{formatdoc, indoc};
    use std::task::{Context, Waker};
    use std::time::Duration;
    use tower::{ServiceBuilder, ServiceExt as _};
    use tower_test::mock;

    type MockInner = mock::Mock<Request<()>, Response<String>>;
    type MockHandle = mock::Handle<Request<()>, Response<String>>;

    /// Circuit breaker over a mock inner service, so each test decides per request what the
    /// dependency does.
    fn make_service<C: Clone>(
        yaml: &str,
        classifier: C,
    ) -> (CircuitBreakerService<C, MockInner>, MockHandle) {
        let config = parse(yaml).expect("valid config");
        let (inner, handle) = mock::pair();
        (
            CircuitBreakerLayer::new("server", config, classifier).layer(inner),
            handle,
        )
    }

    fn ok_response() -> Response<String> {
        Response::new("ok".to_string())
    }

    fn response_with(status: StatusCode) -> Response<String> {
        Response::builder()
            .status(status)
            .body("body".to_string())
            .expect("valid response")
    }

    /// Drives one properly-paired request through `svc`, answers it at the inner mock with
    /// `outcome`, and returns what the caller sees.
    async fn call_with<S>(
        svc: &mut S,
        handle: &mut MockHandle,
        outcome: Result<Response<String>, QosError>,
    ) -> Result<S::Response, S::Error>
    where
        S: Service<Request<()>>,
        S::Error: std::fmt::Debug,
    {
        svc.ready().await.expect("poll_ready ok");
        let call = svc.call(Request::new(()));
        let (_req, send_response) = handle.next_request().await.expect("inner service called");
        match outcome {
            Ok(response) => send_response.send_response(response),
            Err(err) => send_response.send_error(err),
        }
        call.await
    }

    /// Drives one request that reaches the inner service and fails there.
    async fn failing_call<S>(svc: &mut S, handle: &mut MockHandle) -> BoxError
    where
        S: Service<Request<()>, Response = Response<String>, Error = BoxError>,
    {
        call_with(svc, handle, Err(QosError::RateLimitKeyMissing))
            .await
            .expect_err("inner service fails")
    }

    /// Drives one request and asserts the circuit turned it away before the inner service saw it.
    async fn short_circuited_call<S>(
        svc: &mut S,
        handle: &mut MockHandle,
    ) -> Result<S::Response, S::Error>
    where
        S: Service<Request<()>>,
        S::Error: std::fmt::Debug,
    {
        svc.ready().await.expect("poll_ready ok");
        let call = svc.call(Request::new(()));
        assert!(
            handle.poll_request().is_pending(),
            "a rejected request must not reach the inner service"
        );
        call.await
    }

    // ── Inner service bounds ──────────────────────────────────────────────────

    #[tokio::test]
    async fn wraps_a_service_that_is_neither_clone_nor_send() {
        // The sibling QoS layers require only `Service<Req>` and `Error: Into<BoxError>`.
        // A boxed response future would force `Clone + Send + 'static` on the inner service.
        // `mock::Mock` is both, so this one stands in for an inner service that is neither.
        struct Awkward(std::marker::PhantomData<*const ()>);

        impl Service<Request<()>> for Awkward {
            type Response = Response<String>;
            type Error = BoxError;
            type Future = std::future::Ready<Result<Self::Response, Self::Error>>;

            fn poll_ready(
                &mut self,
                _cx: &mut std::task::Context<'_>,
            ) -> Poll<Result<(), Self::Error>> {
                Poll::Ready(Ok(()))
            }

            fn call(&mut self, _req: Request<()>) -> Self::Future {
                std::future::ready(Ok(Response::new("ok".to_string())))
            }
        }

        let config = parse("{}").expect("valid config");
        let service = CircuitBreakerLayer::new("server", config, classifiers::errors_only())
            .layer(Awkward(std::marker::PhantomData));

        let res = service
            .oneshot(Request::new(()))
            .await
            .expect("request should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    // ── Failure classification ────────────────────────────────────────────────

    const TRIP_ON_TWO: &str = indoc! {"
        failure_rate_threshold: 1.0
        window_size: 100
        min_requests: 100
        open_duration: 60s
        consecutive_failures: 2
    "};

    #[tokio::test]
    async fn classifier_counts_server_error_responses_as_failures() {
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, classifiers::http_server_errors());

        // The inner service returns Ok, so only the classifier can trip the circuit.
        for _ in 0..2 {
            let res = call_with(
                &mut svc,
                &mut handle,
                Ok(response_with(StatusCode::BAD_GATEWAY)),
            )
            .await
            .expect("inner service succeeds");
            assert_eq!(
                res.status(),
                StatusCode::BAD_GATEWAY,
                "the classified response reaches the caller unchanged"
            );
        }

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("two classified failures should have opened the circuit");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn errors_only_ignores_server_error_responses() {
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, classifiers::errors_only());

        for _ in 0..5 {
            call_with(
                &mut svc,
                &mut handle,
                Ok(response_with(StatusCode::BAD_GATEWAY)),
            )
            .await
            .expect("inner service succeeds");
        }

        let res = call_with(
            &mut svc,
            &mut handle,
            Ok(response_with(StatusCode::BAD_GATEWAY)),
        )
        .await
        .expect("circuit stays closed when only errors count");
        assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    }

    #[tokio::test]
    async fn http_server_errors_leaves_success_responses_alone() {
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, classifiers::http_server_errors());

        for _ in 0..5 {
            let res = call_with(&mut svc, &mut handle, Ok(ok_response()))
                .await
                .expect("inner service succeeds");
            assert_eq!(res.status(), StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn custom_closure_classifier_trips_the_circuit() {
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, |res: &Response<String>| {
            if res.status() == StatusCode::IM_A_TEAPOT {
                Outcome::Failure
            } else {
                Outcome::Success
            }
        });

        for _ in 0..2 {
            call_with(
                &mut svc,
                &mut handle,
                Ok(response_with(StatusCode::IM_A_TEAPOT)),
            )
            .await
            .expect("inner service succeeds");
        }

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("the closure classified both responses as failures");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    // ── Layer behaviour ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_passes_through() {
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 10
                consecutive_failures: 10
            "},
            classifiers::errors_only(),
        );

        let res = call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("request should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn circuit_trips_on_consecutive_failures() {
        // failure_rate_threshold: 1.0 and min_requests: 100 ensure the rate-based trip won't
        // fire within the first few calls. consecutive_failures: 2 trips after 2 failures.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        // First two calls hit the inner service and fail — consecutive count reaches threshold.
        for _ in 0..2 {
            let err = failing_call(&mut svc, &mut handle).await;
            // Inner service errors propagate as-is (HTTP 500), not as circuit-open (503).
            assert_eq!(
                err.http_status(),
                StatusCode::INTERNAL_SERVER_ERROR,
                "inner errors before circuit trip should propagate unchanged"
            );
        }

        // Third call is rejected by the circuit breaker.
        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    /// A rejection and a failure the dependency raised itself reach the caller as the same
    /// `BoxError`, so the whole point of [`is_circuit_open`] is telling the two apart. The inner
    /// service fails with a `QosError` of its own here, which makes the predicate discriminate on
    /// the variant rather than on the type it happens to be.
    #[tokio::test]
    async fn is_circuit_open_tells_a_rejection_from_a_dependency_failure() {
        let (mut svc, mut handle) =
            make_service("consecutive_failures: 1", classifiers::errors_only());

        let from_dependency = failing_call(&mut svc, &mut handle).await;
        assert!(
            !is_circuit_open(&*from_dependency),
            "the dependency failed; the circuit rejected nothing"
        );

        let rejected = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("one failure should have tripped the circuit");
        assert!(is_circuit_open(&*rejected));
    }

    /// A caller may sit behind an adapter that wraps whatever the stack beneath it raised, so the
    /// whole source chain is checked rather than the outermost error alone.
    #[tokio::test]
    async fn is_circuit_open_looks_through_a_wrapping_error() {
        #[derive(Debug)]
        struct Wrapper(BoxError);

        impl std::fmt::Display for Wrapper {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "while calling the dependency")
            }
        }

        impl std::error::Error for Wrapper {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&*self.0)
            }
        }

        let (mut svc, mut handle) =
            make_service("consecutive_failures: 1", classifiers::errors_only());

        failing_call(&mut svc, &mut handle).await;
        let rejected = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("one failure should have tripped the circuit");

        assert!(is_circuit_open(&Wrapper(rejected)));
    }

    /// The rejection carries how long the circuit will keep turning requests away, so a caller can
    /// tell its own client when to come back rather than repeating the guess.
    #[tokio::test]
    async fn a_rejection_carries_how_long_the_circuit_stays_open() {
        let (mut svc, mut handle) = make_service(
            indoc! {"
                open_duration: 45s
                consecutive_failures: 1
            "},
            classifiers::errors_only(),
        );

        failing_call(&mut svc, &mut handle).await;
        let rejected = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("one failure should have tripped the circuit");

        let rejection = rejected
            .downcast_ref::<CircuitOpen>()
            .expect("the circuit rejected this");
        assert_eq!(rejection.retry_after(), Duration::from_secs(45));
    }

    #[tokio::test]
    async fn circuit_trips_on_failure_rate() {
        // consecutive_failures: 10 ensures consecutive trip won't fire before the rate trip.
        // With min_requests: 2 and failure_rate_threshold: 0.5, two failures (100% rate) trips.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 60s
                consecutive_failures: 10
            "},
            classifiers::errors_only(),
        );

        // Two calls fill the window at 100% failure rate, tripping the circuit.
        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test(start_paused = true)]
    async fn circuit_recovers_after_open_duration() {
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        // Trip the circuit via consecutive failures.
        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }
        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open immediately");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        // Advance clock past open_duration.
        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe reaches the inner service (500), not the circuit breaker (503).
        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(
            err.http_status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "probe should reach the inner service, not be rejected by the circuit"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn rate_based_circuit_recovers_after_open_duration() {
        // consecutive_failures: 10 prevents the consecutive path from firing.
        // min_requests: 2 and failure_rate_threshold: 0.5 trip after 2 failures.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 30s
                consecutive_failures: 10
            "},
            classifiers::errors_only(),
        );

        // Trip the rate-based circuit.
        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }
        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open immediately");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe reaches inner service (500), not circuit (503).
        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(
            err.http_status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "probe should reach the inner service, not be rejected by the circuit"
        );
    }

    #[tokio::test]
    async fn open_circuit_returns_503_response_via_error_layer() {
        let config = parse(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "})
        .expect("valid config");

        let (inner, mut handle) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(CircuitBreakerLayer::new(
                "server",
                config,
                classifiers::errors_only(),
            ))
            .service(inner);

        // Trip the consecutive-failures circuit.
        for _ in 0..2 {
            call_with(&mut svc, &mut handle, Err(QosError::Overloaded))
                .await
                .expect("ErrorLayer converts inner errors to responses");
        }

        let res = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect("ErrorLayer should convert circuit-open error into a response");
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test(start_paused = true)]
    async fn open_circuit_tells_the_client_how_long_to_wait() {
        let config = parse(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 1
            "})
        .expect("valid config");

        let (inner, mut handle) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(CircuitBreakerLayer::new(
                "server",
                config,
                classifiers::errors_only(),
            ))
            .service(inner);

        // One failure opens the circuit.
        call_with(&mut svc, &mut handle, Err(QosError::RateLimitKeyMissing))
            .await
            .expect("ErrorLayer converts the inner error to a response");

        tokio::time::advance(Duration::from_millis(45_500)).await;

        let res = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect("ErrorLayer converts the circuit-open error to a response");
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            res.headers()
                .get(header::RETRY_AFTER)
                .expect("a rejection must tell the client when to come back"),
            // 14.5s remain; the hint rounds up so a client that obeys it does not arrive early.
            "15"
        );
    }

    #[tokio::test]
    async fn clones_of_the_layer_share_one_circuit() {
        let config = parse(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "})
        .expect("valid config");
        let layer = CircuitBreakerLayer::new("server", config, classifiers::errors_only());

        // Two unrelated inner services, each wrapped by its own clone of the layer.
        let (failing_inner, mut failing_handle) = mock::pair::<Request<()>, Response<String>>();
        let (healthy_inner, mut healthy_handle) = mock::pair::<Request<()>, Response<String>>();
        let mut failing = layer.clone().layer(failing_inner);
        let mut healthy = layer.layer(healthy_inner);

        for _ in 0..2 {
            failing_call(&mut failing, &mut failing_handle).await;
        }

        let err = short_circuited_call(&mut healthy, &mut healthy_handle)
            .await
            .expect_err("the circuit tripped by the other service rejects this one too");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    // ── Shared handle ─────────────────────────────────────────────────────────

    fn shared(yaml: &str) -> CircuitBreaker {
        CircuitBreaker::new(parse(yaml).expect("valid config"))
    }

    fn layer_on(circuit: &CircuitBreaker) -> CircuitBreakerLayer<classifiers::ErrorsOnly> {
        CircuitBreakerLayer::new("server", circuit.clone(), classifiers::errors_only())
    }

    #[tokio::test]
    async fn layers_built_on_one_circuit_share_it() {
        let circuit = shared("consecutive_failures: 1");

        // The pipeline is rebuilt: the second layer replaces the first.
        let (old_inner, mut old_handle) = mock::pair::<Request<()>, Response<String>>();
        let mut old = layer_on(&circuit).layer(old_inner);
        failing_call(&mut old, &mut old_handle).await;
        drop(old);

        let (new_inner, mut new_handle) = mock::pair::<Request<()>, Response<String>>();
        let mut new = layer_on(&circuit).layer(new_inner);
        short_circuited_call(&mut new, &mut new_handle)
            .await
            .expect_err("the circuit opened through the old layer");
    }

    /// Takes a circuit through closed, open, half-open and closed again, checking the handle
    /// reports each state.
    async fn state_follows_the_circuit(mode: &str) {
        use crate::circuit_breaker::CircuitState;

        let circuit = CircuitBreaker::new(
            parse(&formatdoc! {"
                open_duration: 30s
                consecutive_failures: 1
                mode: {mode}
            "})
            .expect("valid config"),
        );
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        assert_eq!(circuit.state(), CircuitState::Closed);

        failing_call(&mut svc, &mut mock).await;
        assert_eq!(circuit.state(), CircuitState::Open);

        tokio::time::advance(Duration::from_secs(31)).await;
        assert_eq!(
            circuit.state(),
            CircuitState::Open,
            "no request has arrived since the cooldown"
        );

        svc.ready().await.expect("poll_ready ok");
        let trial = svc.call(Request::new(()));
        let (_req, send_trial) = mock.next_request().await.expect("the trial is sent");
        assert_eq!(circuit.state(), CircuitState::HalfOpen);

        send_trial.send_response(ok_response());
        trial.await.expect("the trial succeeds");
        assert_eq!(circuit.state(), CircuitState::Closed);
    }

    #[tokio::test(start_paused = true)]
    async fn the_handle_reports_an_enforcing_circuits_state() {
        state_follows_the_circuit("enforce").await;
    }

    #[tokio::test(start_paused = true)]
    async fn the_handle_reports_a_measuring_circuits_real_state() {
        state_follows_the_circuit("measure").await;
    }

    #[tokio::test]
    async fn a_rebuilt_layer_reports_through_the_current_meter_provider() {
        // The circuit opens while the first provider is installed. That provider is then
        // replaced, as on a reload that changes the metrics exporter, before the stack is
        // rebuilt.
        let first = TelemetryContext::new();
        let circuit = shared("consecutive_failures: 1");
        let (old_inner, mut old_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut old = layer_on(&circuit).layer(old_inner);
        failing_call(&mut old, &mut old_mock).await;
        drop(first);
        let second = TelemetryContext::new();

        let (new_inner, mut new_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut new = layer_on(&circuit).layer(new_inner);
        short_circuited_call(&mut new, &mut new_mock)
            .await
            .expect_err("the circuit is still open");

        assert_metric!(
            second,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        for state in ["closed", "half_open"] {
            assert_metric!(
                second,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
        assert_metric!(
            second,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
    }

    #[tokio::test]
    async fn a_layer_built_on_an_open_circuit_reports_it_open() {
        let ctx = TelemetryContext::new();
        let circuit = shared("consecutive_failures: 1");
        let (old_inner, mut old_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut old = layer_on(&circuit).layer(old_inner);
        failing_call(&mut old, &mut old_mock).await;
        drop(old);

        // No request passes through the new layer: it starts from the circuit's state.
        let _new = layer_on(&circuit);

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        for state in ["closed", "half_open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_layer_catches_up_with_a_circuit_that_recovered_through_another_layer() {
        let ctx = TelemetryContext::new();
        let circuit = shared(indoc! {"
            consecutive_failures: 1
            open_duration: 30s
        "});
        let (old_inner, mut old_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut old = layer_on(&circuit).layer(old_inner);
        failing_call(&mut old, &mut old_mock).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        // The old stack's probe is in flight when the stack is rebuilt, so the new layer
        // starts at half-open.
        old.ready().await.expect("poll_ready ok");
        let probe = old.call(Request::new(()));
        let (_req, send_response) = old_mock.next_request().await.expect("probe dispatched");
        let (new_inner, mut new_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut new = layer_on(&circuit).layer(new_inner);

        // The probe closes the circuit through the old layer, which is then dropped.
        send_response.send_response(ok_response());
        probe.await.expect("the probe succeeds");
        drop(old);

        // A request through the new layer moves nothing, but brings its reading up to date.
        call_with(&mut new, &mut new_mock, Ok(ok_response()))
            .await
            .expect("the circuit is closed");

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.state" = "closed"
        );
        for state in ["half_open", "open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
        // Catching up is not a transition: only the old layer's one was counted.
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.transition.from" = "half_open",
            "apollo.qos.circuit_breaker.transition.to" = "closed"
        );
    }

    #[tokio::test]
    async fn dropping_every_layer_zeroes_the_state_metric_of_a_kept_circuit() {
        let ctx = TelemetryContext::new();
        let circuit = shared("consecutive_failures: 1");
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        failing_call(&mut svc, &mut mock).await;
        drop(svc);

        // The circuit is still held, and still open, but no layer reports it.
        for state in ["closed", "half_open", "open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        short_circuited_call(&mut svc, &mut mock)
            .await
            .expect_err("the kept circuit is still open");
    }

    // ── Observability ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        let (mut svc, mut handle) = make_service("{}", classifiers::errors_only());
        let res = call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker.requests
          description: The number of requests processed by a circuit breaker
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 1
            is_monotonic: true
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state
          description: Whether a circuit breaker is in the labelled state
          unit: "1"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 0
            is_monotonic: false
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn rejected_request_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 2 so the circuit trips after 2 failures.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }

        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open");

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
          events:
            - name: apollo.qos.circuit_breaker.transition
              attributes:
                apollo.qos.circuit_breaker.name: server
                apollo.qos.circuit_breaker.transition.from: closed
                apollo.qos.circuit_breaker.transition.to: open
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: open
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker.requests
          description: The number of requests processed by a circuit breaker
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 2
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: rejected
                value: 1
            is_monotonic: true
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state
          description: Whether a circuit breaker is in the labelled state
          unit: "1"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 1
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: closed
                  apollo.qos.circuit_breaker.transition.to: open
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn rate_based_rejection_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 10 prevents the consecutive path from firing.
        // min_requests: 2 and failure_rate_threshold: 0.5 trip after 2 failures.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 60s
                consecutive_failures: 10
            "},
            classifiers::errors_only(),
        );

        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }

        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open");

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
          events:
            - name: apollo.qos.circuit_breaker.transition
              attributes:
                apollo.qos.circuit_breaker.name: server
                apollo.qos.circuit_breaker.transition.from: closed
                apollo.qos.circuit_breaker.transition.to: open
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.mode: enforce
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: open
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker.requests
          description: The number of requests processed by a circuit breaker
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 2
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: rejected
                value: 1
            is_monotonic: true
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state
          description: Whether a circuit breaker is in the labelled state
          unit: "1"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 1
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: closed
                  apollo.qos.circuit_breaker.transition.to: open
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn dropping_every_service_zeroes_the_state_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 2 so the circuit is open by the time it is dropped.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }
        drop(svc);

        // A circuit removed on a config reload must stop counting towards the state it was
        // last in, rather than leaving it pinned at 1 for the life of the process.
        for state in ["closed", "half_open", "open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn probe_request_emits_probe_status_and_half_open_state() {
        let ctx = TelemetryContext::new();

        // Trip circuit via consecutive failures, then advance past open_duration.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }
        // Circuit is now open.
        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("circuit should be open");

        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe: reaches inner service, which still fails (500 not 503).
        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(err.http_status(), StatusCode::INTERNAL_SERVER_ERROR);

        // The probe span carries state=half_open and the requests counter shows status=probe.
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
        assert_span!(
            ctx,
            "apollo.qos.circuit_breaker",
            "apollo.qos.circuit_breaker.state" = "half_open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn recovery_is_judged_on_several_concurrent_trials() {
        let ctx = TelemetryContext::new();
        // Three trials at 0.5: two failures reopen the circuit, two successes close it.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                open_duration: 30s
                consecutive_failures: 1
                recovery:
                  trials: 3
            "},
            classifiers::errors_only(),
        );
        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        let mut trials = Vec::new();
        for _ in 0..3 {
            svc.ready().await.expect("poll_ready ok");
            let call = svc.call(Request::new(()));
            let (_req, send_response) = handle
                .next_request()
                .await
                .expect("every trial reaches the inner service");
            trials.push((call, send_response));
        }
        let rejected = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("every trial slot is taken");
        let rejected = rejected
            .downcast_ref::<CircuitOpen>()
            .expect("a circuit rejection");
        assert_eq!(rejected.retry_after(), Duration::from_secs(1));

        let (third, _third_response) = trials.pop().expect("three trials");
        for (call, send_response) in trials {
            send_response.send_response(ok_response());
            call.await.expect("the trial succeeds");
        }
        drop(third);

        // Two successes closed the circuit without waiting for the third trial.
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("a closed circuit forwards the request");
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 3,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
        for (from, to) in [
            ("closed", "open"),
            ("open", "half_open"),
            ("half_open", "closed"),
        ] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.transitions",
                value: 1,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.transition.from" = from,
                "apollo.qos.circuit_breaker.transition.to" = to
            );
        }
    }

    // ── Ramp ──────────────────────────────────────────────────────────────────

    /// Settings for a circuit in `mode` that opens on one failure and recovers on `trials`
    /// trials, ramping at `first_step` for a minute.
    fn ramp_yaml(trials: u32, first_step: f64, mode: &str) -> String {
        formatdoc! {"
            open_duration: 30s
            consecutive_failures: 1
            mode: {mode}
            recovery:
              trials: {trials}
              ramp:
                steps: [{first_step}, 1.0]
                step_duration: 60s
        "}
    }

    /// An enforcing circuit breaker on [`ramp_yaml`]'s settings, over a mock inner service.
    fn ramp_service(
        trials: u32,
        first_step: f64,
    ) -> (
        CircuitBreakerService<classifiers::ErrorsOnly, MockInner>,
        MockHandle,
    ) {
        make_service(
            &ramp_yaml(trials, first_step, "enforce"),
            classifiers::errors_only(),
        )
    }

    /// Trip the circuit and wait out its cooldown, so the next request readied starts the ramp.
    async fn trip_and_cool_down<S>(svc: &mut S, handle: &mut MockHandle)
    where
        S: Service<Request<()>, Response = Response<String>, Error = BoxError>,
    {
        failing_call(svc, handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;
    }

    /// Trip the circuit, wait out the cooldown and send the trial that starts the ramp.
    async fn start_ramp<S>(svc: &mut S, handle: &mut MockHandle)
    where
        S: Service<Request<()>, Response = Response<String>, Error = BoxError>,
    {
        trip_and_cool_down(svc, handle).await;
        call_with(svc, handle, Ok(ok_response()))
            .await
            .expect("the request that starts the ramp is admitted");
    }

    fn poll_ready_now<S: Service<Request<()>>>(svc: &mut S) -> Poll<Result<(), S::Error>> {
        svc.poll_ready(&mut Context::from_waker(Waker::noop()))
    }

    fn assert_ready_now<S: Service<Request<()>>>(svc: &mut S) {
        assert!(matches!(poll_ready_now(svc), Poll::Ready(Ok(()))));
    }

    /// Assert `err` is the ramp turning a request away, not an open circuit.
    fn assert_throttled(err: &BoxError) {
        assert!(
            !is_circuit_open(&**err),
            "a throttled request is not an open circuit"
        );
        let throttled = err
            .downcast_ref::<CircuitThrottled>()
            .expect("a ramp rejection");
        assert_eq!(throttled.retry_after(), Duration::from_secs(1));
    }

    /// Await a call already made: answer it with success if it reached the inner service, or
    /// assert the ramp turned it away. Returns whether it was sent.
    async fn sent_or_throttled<F>(call: F, handle: &mut MockHandle) -> bool
    where
        F: Future<Output = Result<Response<String>, BoxError>>,
    {
        // A throttled call never reaches the inner service, so bound the wait.
        match tokio::time::timeout(Duration::from_millis(1), handle.next_request()).await {
            Ok(Some((_req, send_response))) => {
                send_response.send_response(ok_response());
                call.await.expect("the admitted call succeeds");
                true
            }
            _ => {
                assert_throttled(&call.await.expect_err("the ramp throttles the call"));
                false
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_ramp_throttles_without_readying_the_inner_service() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        start_ramp(&mut svc, &mut handle).await;

        // The inner service now parks any caller that polls it, so being ready shows the
        // circuit turned the request away without asking it.
        handle.allow(0);
        for _ in 0..3 {
            assert_ready_now(&mut svc);
            let err = svc
                .call(Request::new(()))
                .await
                .expect_err("the ramp turns the request away");
            assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_throttled(&err);
        }

        handle.allow(1);
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("every fourth request is admitted");
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 3,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_throttled_after_the_circuit_closes_is_not_an_open_circuit() {
        let (mut svc, mut handle) = ramp_service(1, 0.25);
        // One trial: the request that starts the ramp closes the circuit.
        start_ramp(&mut svc, &mut handle).await;

        handle.allow(1);
        svc.ready().await.expect("poll_ready ok");
        assert!(!sent_or_throttled(svc.call(Request::new(())), &mut handle).await);
    }

    #[tokio::test(start_paused = true)]
    async fn polling_again_before_call_spends_no_more_of_the_ramp() {
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        start_ramp(&mut svc, &mut handle).await;
        handle.allow(0);
        for _ in 0..3 {
            assert_ready_now(&mut svc);
            assert!(!sent_or_throttled(svc.call(Request::new(())), &mut handle).await);
        }

        // The ramp admits the fourth request, which then waits on the inner service.
        for _ in 0..3 {
            assert!(poll_ready_now(&mut svc).is_pending());
        }
        // Once the inner service is ready, polling again neither spends a share nor sheds the
        // request.
        handle.allow(1);
        for _ in 0..3 {
            assert_ready_now(&mut svc);
        }
        assert!(sent_or_throttled(svc.call(Request::new(())), &mut handle).await);

        // Had each repeated poll spent a share, the next request would be admitted too.
        assert_ready_now(&mut svc);
        assert!(!sent_or_throttled(svc.call(Request::new(())), &mut handle).await);
    }

    /// Send 4 pairs of requests through a ramp at 50%, the way request deduplication does:
    /// both services of a pair are readied, then one is called and the other dropped. Returns
    /// how many calls reached the inner service.
    async fn calls_admitted_for_joined_pairs(follower_polled_first: bool) -> usize {
        let (mut svc, mut handle) = ramp_service(10, 0.5);
        start_ramp(&mut svc, &mut handle).await;
        handle.allow(100);

        let mut admitted = 0;
        for _ in 0..4 {
            let mut leader = svc.clone();
            let mut follower = svc.clone();
            let (first, second) = if follower_polled_first {
                (&mut follower, &mut leader)
            } else {
                (&mut leader, &mut follower)
            };
            assert_ready_now(first);
            assert_ready_now(second);

            let call = leader.call(Request::new(()));
            drop(follower);
            if sent_or_throttled(call, &mut handle).await {
                admitted += 1;
            }
        }
        admitted
    }

    #[tokio::test(start_paused = true)]
    async fn the_ramp_counts_calls_not_services_dropped_after_polling() {
        assert_eq!(calls_admitted_for_joined_pairs(false).await, 2);
        assert_eq!(calls_admitted_for_joined_pairs(true).await, 2);
    }

    /// A ramp at 25% whose next request is admitted, over an inner service that parks every
    /// caller, so an admitted request waits on it and a throttled one is ready at once.
    async fn ramp_admitting_the_next_request() -> (
        CircuitBreakerService<classifiers::ErrorsOnly, MockInner>,
        MockHandle,
    ) {
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        start_ramp(&mut svc, &mut handle).await;
        handle.allow(0);
        for _ in 0..3 {
            assert_ready_now(&mut svc);
            assert!(!sent_or_throttled(svc.call(Request::new(())), &mut handle).await);
        }
        (svc, handle)
    }

    #[tokio::test(start_paused = true)]
    async fn a_service_dropped_while_the_inner_service_is_pending_hands_its_admission_back() {
        let (svc, _handle) = ramp_admitting_the_next_request().await;
        let mut admitted = svc.clone();
        assert!(poll_ready_now(&mut admitted).is_pending());
        drop(admitted);

        // Had the dropped service kept the admission, this request would be throttled.
        let mut next = svc.clone();
        assert!(poll_ready_now(&mut next).is_pending());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_inner_readiness_check_hands_the_admission_back() {
        let (svc, mut handle) = ramp_admitting_the_next_request().await;
        let mut admitted = svc.clone();
        assert!(poll_ready_now(&mut admitted).is_pending());
        handle.send_error(QosError::RateLimitKeyMissing);
        assert!(matches!(poll_ready_now(&mut admitted), Poll::Ready(Err(_))));

        // Had the failed request kept the admission, this one would be throttled.
        let mut next = svc.clone();
        assert!(poll_ready_now(&mut next).is_pending());
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_rejected_for_want_of_a_trial_slot_spends_none_of_the_ramp() {
        // At 75%, runs go shed, admit, admit, admit.
        let (mut svc, mut handle) = ramp_service(2, 0.75);
        handle.allow(100);
        trip_and_cool_down(&mut svc, &mut handle).await;

        // The request that enters half-open takes the first trial slot and stays in flight.
        let mut first = svc.clone();
        assert_ready_now(&mut first);
        let first_call = first.call(Request::new(()));
        let (_req, first_response) = handle.next_request().await.expect("first trial sent");

        assert_ready_now(&mut svc);
        assert_throttled(
            &svc.call(Request::new(()))
                .await
                .expect_err("the ramp sheds the first of its run"),
        );

        // Both are admitted by the ramp while one trial slot is free; the second to call
        // finds it taken.
        let mut second = svc.clone();
        let mut third = svc.clone();
        assert_ready_now(&mut second);
        assert_ready_now(&mut third);
        let second_call = second.call(Request::new(()));
        let (_req, second_response) = handle.next_request().await.expect("second trial sent");
        let err = third
            .call(Request::new(()))
            .await
            .expect_err("every trial slot is taken");
        assert!(is_circuit_open(&*err));

        first_response.send_response(ok_response());
        second_response.send_response(ok_response());
        first_call.await.expect("first trial succeeds");
        second_call.await.expect("second trial succeeds");

        // The circuit has closed and the ramp carries on. Had the rejected request spent its
        // admission, only one more request would pass before the next shed.
        for _ in 0..2 {
            assert_ready_now(&mut svc);
            assert!(sent_or_throttled(svc.call(Request::new(())), &mut handle).await);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_throttled_before_the_circuit_reopens_is_rejected() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = ramp_service(2, 0.25);
        handle.allow(100);
        trip_and_cool_down(&mut svc, &mut handle).await;

        // The request that enters half-open is the first trial, and stays in flight.
        let mut trial = svc.clone();
        assert_ready_now(&mut trial);
        let trial_call = trial.call(Request::new(()));
        let (_req, trial_response) = handle.next_request().await.expect("trial sent");

        // The ramp sheds the next request at readiness, while a trial slot is still free.
        let mut throttled = svc.clone();
        assert_ready_now(&mut throttled);

        // The trial fails and the circuit reopens before the shed request is called.
        trial_response.send_error(QosError::RateLimitKeyMissing);
        trial_call.await.expect_err("the trial fails");

        let err = throttled
            .call(Request::new(()))
            .await
            .expect_err("the open circuit turns the request away");
        let rejected = err
            .downcast_ref::<CircuitOpen>()
            .expect("an open-circuit rejection");
        assert_eq!(rejected.retry_after(), Duration::from_secs(30));
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn requests_readied_as_the_cooldown_ends_pass_only_at_the_ramps_share() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        handle.allow(100);
        trip_and_cool_down(&mut svc, &mut handle).await;

        // All eight are polled before the first is sent, while the circuit is still open. With
        // the inner service not ready, only the ramp's admissions wait on it.
        handle.allow(0);
        let mut services: Vec<_> = (0..8).map(|_| svc.clone()).collect();
        let waiting: Vec<bool> = services
            .iter_mut()
            .map(|service| poll_ready_now(service).is_pending())
            .collect();
        assert_eq!(
            waiting,
            [true, false, false, false, true, false, false, false]
        );
        handle.allow(100);
        for service in &mut services {
            assert_ready_now(service);
        }
        let mut sent = 0;
        for mut service in services {
            if sent_or_throttled(service.call(Request::new(())), &mut handle).await {
                sent += 1;
            }
        }

        assert_eq!(sent, 2, "only the ramp's quarter become trials");
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 6,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_shed_request_called_before_the_first_admitted_one_is_throttled() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        handle.allow(100);
        trip_and_cool_down(&mut svc, &mut handle).await;

        // The first request starts the ramp and is admitted; the second is shed. Both are
        // readied while the circuit is still open.
        let mut admitted = svc.clone();
        assert_ready_now(&mut admitted);
        let mut shed = svc.clone();
        assert_ready_now(&mut shed);

        // The shed request is called first, so the circuit has not yet gone half-open.
        assert!(!sent_or_throttled(shed.call(Request::new(())), &mut handle).await);
        assert!(sent_or_throttled(admitted.call(Request::new(())), &mut handle).await);

        // The shed request kept its share, so the run goes on: the next two are shed, then one
        // passes. Kept alive, because dropping a readied service hands its decision back.
        handle.allow(0);
        let mut next: Vec<_> = (0..4).map(|_| svc.clone()).collect();
        let waiting: Vec<bool> = next
            .iter_mut()
            .map(|service| poll_ready_now(service).is_pending())
            .collect();
        assert_eq!(waiting, [false, false, true, false]);
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_readied_before_the_circuit_opened_asks_the_ramp_again() {
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        handle.allow(100);
        let mut early = svc.clone();
        assert_ready_now(&mut early);

        start_ramp(&mut svc, &mut handle).await;

        // Its inner service was readied, so it would be sent at once if the ramp admitted it.
        assert!(!sent_or_throttled(early.call(Request::new(())), &mut handle).await);
    }

    #[tokio::test(start_paused = true)]
    async fn polling_a_throttled_request_again_spends_no_more_of_the_ramp() {
        let (mut svc, mut handle) = ramp_service(10, 0.25);
        start_ramp(&mut svc, &mut handle).await;
        handle.allow(0);

        // Four asks at 25% would admit one. The request stays throttled, so the inner service,
        // which parks any caller, is never polled.
        for _ in 0..4 {
            assert_ready_now(&mut svc);
        }
        svc.call(Request::new(()))
            .await
            .expect_err("the first request of the run is throttled");

        // The run of four carries on from that one request.
        for _ in 0..2 {
            assert_ready_now(&mut svc);
            svc.call(Request::new(())).await.expect_err("throttled");
        }
        handle.allow(1);
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the fourth request is admitted");
    }

    // ── Measure mode ──────────────────────────────────────────────────────────

    /// Opens on one failure and recovers on one trial, measuring rather than enforcing.
    const MEASURE: &str = indoc! {"
        open_duration: 30s
        consecutive_failures: 1
        mode: measure
    "};

    #[tokio::test(start_paused = true)]
    async fn a_measuring_circuit_forwards_what_it_would_reject() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(MEASURE, classifiers::errors_only());
        failing_call(&mut svc, &mut handle).await;

        // The circuit is open, yet it readies the inner service, which now parks any caller.
        handle.allow(0);
        assert!(poll_ready_now(&mut svc).is_pending());

        handle.allow(1);
        let res = call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the request is forwarded");
        assert_eq!(res.status(), StatusCode::OK);
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.state" = "open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_forwarded_in_half_open_does_not_decide_the_recovery() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(MEASURE, classifiers::errors_only());
        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        svc.ready().await.expect("poll_ready ok");
        let trial = svc.call(Request::new(()));
        let (_req, send_trial) = handle
            .next_request()
            .await
            .expect("the trial reaches the inner service");

        // No trial slot is free, so this request is forwarded in place of a rejection. As a
        // trial its failure would reopen the circuit.
        let err = failing_call(&mut svc, &mut handle).await;
        assert!(!is_circuit_open(&*err), "the error is the inner service's");

        send_trial.send_response(ok_response());
        trial.await.expect("the trial succeeds");
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.transition.from" = "half_open",
            "apollo.qos.circuit_breaker.transition.to" = "closed"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_measured_request_forwarded_for_want_of_a_trial_slot_spends_none_of_the_ramp() {
        // At 75%, runs go shed, admit, admit, admit.
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) =
            make_service(&ramp_yaml(2, 0.75, "measure"), classifiers::errors_only());
        handle.allow(100);
        trip_and_cool_down(&mut svc, &mut handle).await;

        // The request that enters half-open takes the first trial slot and stays in flight.
        let mut first = svc.clone();
        assert_ready_now(&mut first);
        let first_call = first.call(Request::new(()));
        let (_req, first_response) = handle.next_request().await.expect("first trial sent");

        // The ramp sheds the first of its run, which a measuring circuit forwards.
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the shed request is forwarded");

        // Both are admitted by the ramp while one trial slot is free; the second to call
        // finds it taken and is forwarded in place of a rejection.
        let mut second = svc.clone();
        let mut third = svc.clone();
        assert_ready_now(&mut second);
        assert_ready_now(&mut third);
        let second_call = second.call(Request::new(()));
        let (_req, second_response) = handle.next_request().await.expect("second trial sent");
        let third_call = third.call(Request::new(()));
        let (_req, third_response) = handle.next_request().await.expect("third forwarded");
        third_response.send_response(ok_response());
        third_call.await.expect("the forwarded request succeeds");

        first_response.send_response(ok_response());
        second_response.send_response(ok_response());
        first_call.await.expect("first trial succeeds");
        second_call.await.expect("second trial succeeds");

        // The circuit has closed and the ramp carries on. Had the forwarded request spent its
        // admission, the second of these would count as throttled.
        for _ in 0..2 {
            call_with(&mut svc, &mut handle, Ok(ok_response()))
                .await
                .expect("the request succeeds");
        }

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
        // The failure that opened the circuit, then the two the ramp admitted.
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 3,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.status" = "accepted"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_measuring_ramp_forwards_what_it_would_throttle_without_recording_it() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) =
            make_service(&ramp_yaml(1, 0.25, "measure"), classifiers::errors_only());
        // The one trial succeeds, so the circuit closes and the ramp carries on.
        start_ramp(&mut svc, &mut handle).await;

        // Each of these would open the circuit again if its failure were recorded.
        for _ in 0..3 {
            let err = failing_call(&mut svc, &mut handle).await;
            assert!(!is_circuit_open(&*err), "the error is the inner service's");
        }
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the ramp admits the fourth request");

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 3,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "accepted"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.transition.from" = "closed",
            "apollo.qos.circuit_breaker.transition.to" = "open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_measuring_ramp_counts_forwarded_calls_and_hands_back_dropped_ones() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) =
            make_service(&ramp_yaml(1, 0.25, "measure"), classifiers::errors_only());
        start_ramp(&mut svc, &mut handle).await;
        handle.allow(100);

        // Each of these would be throttled, so it readies the inner service; dropping it
        // before call hands its share back.
        for _ in 0..3 {
            let mut dropped = svc.clone();
            assert_ready_now(&mut dropped);
        }

        // The run of four starts again: three forwards the ramp would throttle, then an
        // admission, then the next run.
        for _ in 0..5 {
            call_with(&mut svc, &mut handle, Ok(ok_response()))
                .await
                .expect("a measuring circuit forwards");
        }
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 4,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "throttled"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "accepted"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_measuring_circuit_reports_its_mode() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(MEASURE, classifiers::errors_only());
        failing_call(&mut svc, &mut handle).await;
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the request is forwarded");

        assert_span!(
            ctx,
            "apollo.qos.circuit_breaker",
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.transition.from" = "closed",
            "apollo.qos.circuit_breaker.transition.to" = "open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn only_the_mode_tells_a_forwarded_request_from_a_rejected_one() {
        let ctx = TelemetryContext::new();
        let (mut enforcing, mut enforcing_inner) = make_service(
            "open_duration: 30s\nconsecutive_failures: 1",
            classifiers::errors_only(),
        );
        failing_call(&mut enforcing, &mut enforcing_inner).await;
        short_circuited_call(&mut enforcing, &mut enforcing_inner)
            .await
            .expect_err("the enforcing circuit rejects");

        let (mut measuring, mut measuring_inner) =
            make_service(MEASURE, classifiers::errors_only());
        failing_call(&mut measuring, &mut measuring_inner).await;
        call_with(&mut measuring, &mut measuring_inner, Ok(ok_response()))
            .await
            .expect("the measuring circuit forwards");

        for mode in ["enforce", "measure"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.requests",
                value: 1,
                "apollo.qos.circuit_breaker.name" = "server",
                "apollo.qos.circuit_breaker.mode" = mode,
                "apollo.qos.circuit_breaker.status" = "rejected"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_mode_change_moves_the_state_series() {
        let ctx = TelemetryContext::new();
        let circuit = shared(MEASURE);
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        failing_call(&mut svc, &mut mock).await;

        // `set_mode` has no request, so the series move at the layer's next one.
        circuit.set_mode(Mode::Enforce);
        short_circuited_call(&mut svc, &mut mock)
            .await
            .expect_err("the circuit is open, and now enforces");

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        for state in ["closed", "half_open", "open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.mode" = "measure",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
        for state in ["closed", "half_open"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.mode" = "enforce",
                "apollo.qos.circuit_breaker.state" = state
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_rejection_readied_before_a_switch_to_measure_reports_enforce() {
        let ctx = TelemetryContext::new();
        let circuit = shared(indoc! {"
            open_duration: 30s
            consecutive_failures: 1
        "});
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        failing_call(&mut svc, &mut mock).await;

        // Readiness turns the request away without readying the inner service, so it cannot
        // be forwarded once the circuit measures.
        assert_ready_now(&mut svc);
        circuit.set_mode(Mode::Measure);
        let err = svc
            .call(Request::new(()))
            .await
            .expect_err("the request was already turned away");
        assert!(is_circuit_open(&*err));
        assert!(mock.poll_request().is_pending());

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
        assert_span!(
            ctx,
            "apollo.qos.circuit_breaker",
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.state" = "open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn each_layer_follows_a_mode_change_at_its_next_request() {
        let ctx = TelemetryContext::new();
        let circuit = shared(indoc! {"
            open_duration: 30s
            consecutive_failures: 1
        "});
        let (first_inner, mut first_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut first =
            CircuitBreakerLayer::new("first", circuit.clone(), classifiers::errors_only())
                .layer(first_inner);
        let (second_inner, mut second_mock) = mock::pair::<Request<()>, Response<String>>();
        let mut second =
            CircuitBreakerLayer::new("second", circuit.clone(), classifiers::errors_only())
                .layer(second_inner);
        call_with(&mut first, &mut first_mock, Ok(ok_response()))
            .await
            .expect("the circuit is closed");

        circuit.set_mode(Mode::Measure);
        call_with(&mut first, &mut first_mock, Ok(ok_response()))
            .await
            .expect("the circuit is closed");
        call_with(&mut second, &mut second_mock, Ok(ok_response()))
            .await
            .expect("the circuit is closed");

        for name in ["first", "second"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 1,
                "apollo.qos.circuit_breaker.name" = name,
                "apollo.qos.circuit_breaker.mode" = "measure",
                "apollo.qos.circuit_breaker.state" = "closed"
            );
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.state",
                value: 0,
                "apollo.qos.circuit_breaker.name" = name,
                "apollo.qos.circuit_breaker.mode" = "enforce",
                "apollo.qos.circuit_breaker.state" = "closed"
            );
        }
        // Following the mode is not a transition.
        assert!(
            !format!("{:?}", ctx.metrics()).contains("apollo.qos.circuit_breaker.transitions"),
            "no transition was counted"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_mode_change_applies_to_the_next_request() {
        let circuit = shared(MEASURE);
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        failing_call(&mut svc, &mut mock).await;
        call_with(&mut svc, &mut mock, Ok(ok_response()))
            .await
            .expect("a measuring circuit forwards");

        circuit.set_mode(Mode::Enforce);
        short_circuited_call(&mut svc, &mut mock)
            .await
            .expect_err("the circuit is still open, and now enforces");

        circuit.set_mode(Mode::Measure);
        call_with(&mut svc, &mut mock, Ok(ok_response()))
            .await
            .expect("measuring again, it forwards");
    }

    #[tokio::test(start_paused = true)]
    async fn a_trial_outstanding_across_a_mode_change_still_decides_the_recovery() {
        let circuit = shared(MEASURE);
        let (inner, mut mock) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        failing_call(&mut svc, &mut mock).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        svc.ready().await.expect("poll_ready ok");
        let trial = svc.call(Request::new(()));
        let (_req, send_trial) = mock
            .next_request()
            .await
            .expect("the trial reaches the inner service");

        circuit.set_mode(Mode::Enforce);
        short_circuited_call(&mut svc, &mut mock)
            .await
            .expect_err("the only trial slot is taken");

        send_trial.send_response(ok_response());
        trial.await.expect("the trial succeeds");
        call_with(&mut svc, &mut mock, Ok(ok_response()))
            .await
            .expect("the trial closed the circuit");
    }

    // ── Measure mode against enforce mode ─────────────────────────────────────

    fn differential_yaml(mode: &str) -> String {
        formatdoc! {"
            window_size: 20
            min_requests: 10
            failure_rate_threshold: 0.5
            consecutive_failures: 3
            open_duration: 5s
            mode: {mode}
            recovery:
              trials: 2
              ramp:
                steps: [0.25, 0.5, 1.0]
                step_duration: 5s
        "}
    }

    /// Whether each request fails, drawn from a seed so both modes see the same sequence.
    struct Outcomes(u64);

    impl Outcomes {
        fn next_fails(&mut self) -> bool {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % 10 < 4
        }
    }

    fn answer_if_sent(handle: &mut MockHandle, fails: bool) {
        // A request that is sent reaches the mock during `call`. Waiting for one that is not
        // would move the paused clock in enforce mode only.
        if let Some(Some((_req, send_response))) = handle.next_request().now_or_never() {
            if fails {
                send_response.send_error(QosError::RateLimitKeyMissing);
            } else {
                send_response.send_response(ok_response());
            }
        }
    }

    async fn states_one_at_a_time(mode: &str, seed: u64) -> Vec<CircuitState> {
        let circuit = shared(&differential_yaml(mode));
        let (inner, mut handle) = mock::pair::<Request<()>, Response<String>>();
        let mut svc = layer_on(&circuit).layer(inner);
        let mut outcomes = Outcomes(seed);
        let mut states = Vec::new();
        for _ in 0..600 {
            svc.ready().await.expect("poll_ready ok");
            let call = svc.call(Request::new(()));
            answer_if_sent(&mut handle, outcomes.next_fails());
            let _ = call.await;
            states.push(circuit.state());
            tokio::time::advance(Duration::from_millis(1700)).await;
        }
        states
    }

    /// Two requests at a time, both called before either is answered.
    async fn states_in_pairs(mode: &str, seed: u64) -> Vec<CircuitState> {
        let circuit = shared(&differential_yaml(mode));
        let layer = layer_on(&circuit);
        let (first_inner, mut first_handle) = mock::pair::<Request<()>, Response<String>>();
        let (second_inner, mut second_handle) = mock::pair::<Request<()>, Response<String>>();
        let mut first = layer.layer(first_inner);
        let mut second = layer.layer(second_inner);
        let mut outcomes = Outcomes(seed);
        let mut states = Vec::new();
        for _ in 0..300 {
            first.ready().await.expect("poll_ready ok");
            second.ready().await.expect("poll_ready ok");
            let first_call = first.call(Request::new(()));
            let second_call = second.call(Request::new(()));
            answer_if_sent(&mut first_handle, outcomes.next_fails());
            answer_if_sent(&mut second_handle, outcomes.next_fails());
            let _ = first_call.await;
            states.push(circuit.state());
            let _ = second_call.await;
            states.push(circuit.state());
            tokio::time::advance(Duration::from_millis(1700)).await;
        }
        states
    }

    fn state_changes(states: &[CircuitState]) -> usize {
        states.windows(2).filter(|pair| pair[0] != pair[1]).count()
    }

    #[tokio::test(start_paused = true)]
    async fn measuring_and_enforcing_circuits_go_through_the_same_states() {
        for seed in 0..20 {
            let enforcing = states_one_at_a_time("enforce", seed).await;
            let measuring = states_one_at_a_time("measure", seed).await;
            assert_eq!(measuring, enforcing, "seed {seed}");
            assert!(state_changes(&enforcing) >= 10, "seed {seed} barely moves");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn measuring_and_enforcing_circuits_go_through_the_same_states_in_pairs() {
        for seed in 0..20 {
            let enforcing = states_in_pairs("enforce", seed).await;
            let measuring = states_in_pairs("measure", seed).await;
            assert_eq!(measuring, enforcing, "seed {seed}");
            assert!(state_changes(&enforcing) >= 10, "seed {seed} barely moves");
        }
    }

    // ── Mode per call ─────────────────────────────────────────────────────────

    /// Reads a call's mode from its request: tests put the mode in the request's extensions.
    fn mode_from_request(request: &Request<()>) -> Option<Mode> {
        request.extensions().get::<Mode>().copied()
    }

    type ChoosingService =
        CircuitBreakerService<classifiers::ErrorsOnly, MockInner, fn(&Request<()>) -> Option<Mode>>;

    /// Like [`make_service`], with each call's mode read from its request.
    fn make_choosing_service(yaml: &str) -> (ChoosingService, MockHandle) {
        let config = parse(yaml).expect("valid config");
        let (inner, handle) = mock::pair();
        let layer = CircuitBreakerLayer::new("server", config, classifiers::errors_only())
            .with_call_mode(mode_from_request as fn(&Request<()>) -> Option<Mode>);
        (layer.layer(inner), handle)
    }

    /// Sends one request in `mode` (`None` for the circuit's), and answers it with `outcome`
    /// if it reaches the inner service.
    async fn send_in(
        svc: &mut ChoosingService,
        handle: &mut MockHandle,
        mode: Option<Mode>,
        outcome: Result<Response<String>, QosError>,
    ) -> Result<Response<String>, BoxError> {
        svc.ready().await.expect("poll_ready ok");
        let mut request = Request::new(());
        if let Some(mode) = mode {
            request.extensions_mut().insert(mode);
        }
        let call = svc.call(request);
        if let Poll::Ready(Some((_req, send_response))) = handle.poll_request() {
            match outcome {
                Ok(response) => send_response.send_response(response),
                Err(err) => send_response.send_error(err),
            }
        }
        call.await
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_that_measures_is_forwarded_through_an_open_circuit() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_choosing_service("consecutive_failures: 1");
        failing_call(&mut svc, &mut handle).await;

        // The circuit is open and enforcing, yet the layer readies the inner service, which
        // now parks any caller, because any call may choose to measure.
        handle.allow(0);
        assert!(poll_ready_now(&mut svc).is_pending());
        handle.allow(2);

        let res = send_in(
            &mut svc,
            &mut handle,
            Some(Mode::Measure),
            Ok(ok_response()),
        )
        .await
        .expect("the call that measures is forwarded");
        assert_eq!(res.status(), StatusCode::OK);
        let err = send_in(&mut svc, &mut handle, None, Ok(ok_response()))
            .await
            .expect_err("a call in the circuit's mode is rejected");
        assert!(is_circuit_open(&*err));

        for mode in ["enforce", "measure"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.requests",
                value: 1,
                "apollo.qos.circuit_breaker.mode" = mode,
                "apollo.qos.circuit_breaker.status" = "rejected"
            );
            assert_span!(
                ctx,
                "apollo.qos.circuit_breaker",
                "apollo.qos.circuit_breaker.mode" = mode,
                "apollo.qos.circuit_breaker.state" = "open"
            );
        }
        // The circuit's own signals keep its configured mode.
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.state",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.state" = "open"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.transition.to" = "open"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_call_that_enforces_is_rejected_by_a_measuring_circuit() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_choosing_service(MEASURE);
        failing_call(&mut svc, &mut handle).await;

        let err = send_in(
            &mut svc,
            &mut handle,
            Some(Mode::Enforce),
            Ok(ok_response()),
        )
        .await
        .expect_err("the call that enforces is rejected");
        assert!(is_circuit_open(&*err));
        send_in(&mut svc, &mut handle, None, Ok(ok_response()))
            .await
            .expect("a call in the circuit's mode is forwarded");

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.status" = "rejected"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn calls_that_measure_take_trial_slots_as_any_call_does() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) =
            make_choosing_service("open_duration: 30s\nconsecutive_failures: 1");
        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        // A call that measures takes the only trial slot, and its outcome is recorded.
        svc.ready().await.expect("poll_ready ok");
        let mut request = Request::new(());
        request.extensions_mut().insert(Mode::Measure);
        let trial = svc.call(request);
        let (_req, send_trial) = handle
            .next_request()
            .await
            .expect("the trial reaches the inner service");

        // The next call that measures finds no free slot: it is forwarded without one, and
        // its failure, which as a trial would reopen the circuit, is not recorded. A call in
        // the circuit's mode is rejected and takes no slot either.
        let err = send_in(
            &mut svc,
            &mut handle,
            Some(Mode::Measure),
            Err(QosError::RateLimitKeyMissing),
        )
        .await
        .expect_err("the inner service fails");
        assert!(!is_circuit_open(&*err), "the error is the inner service's");
        let err = send_in(&mut svc, &mut handle, None, Ok(ok_response()))
            .await
            .expect_err("no trial slot is free");
        assert!(is_circuit_open(&*err));

        send_trial.send_response(ok_response());
        trial.await.expect("the trial succeeds");
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 1,
            "apollo.qos.circuit_breaker.mode" = "measure",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.transition.from" = "half_open",
            "apollo.qos.circuit_breaker.transition.to" = "closed"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_ramp_spends_the_same_share_whichever_calls_measure() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_choosing_service(&ramp_yaml(10, 0.25, "enforce"));
        start_ramp(&mut svc, &mut handle).await;

        // At 25%, every fourth call passes, as when every call enforces. Calls the ramp would
        // shed are forwarded when they measure and refused when they enforce.
        let modes = [Some(Mode::Measure), None, Some(Mode::Measure), None, None];
        let mut passed = Vec::new();
        for mode in modes {
            let result = send_in(&mut svc, &mut handle, mode, Ok(ok_response())).await;
            passed.push(result.is_ok());
        }
        assert_eq!(passed, [true, false, true, true, false]);

        for mode in ["enforce", "measure"] {
            assert_metric!(
                ctx,
                "apollo.qos.circuit_breaker.requests",
                value: 2,
                "apollo.qos.circuit_breaker.mode" = mode,
                "apollo.qos.circuit_breaker.status" = "throttled"
            );
        }
        // The call that starts the ramp, and the fourth, are trials: the circuit is still
        // judging its recovery.
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.mode" = "enforce",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_readied_call_dropped_before_it_is_made_hands_back_its_share() {
        let (mut svc, mut handle) = make_choosing_service(&ramp_yaml(10, 0.25, "enforce"));
        start_ramp(&mut svc, &mut handle).await;

        // The ramp decides at readiness, before any call's mode is known, so each of these
        // holds a decision while it waits on the inner service. Dropping it hands that back.
        handle.allow(0);
        for _ in 0..3 {
            let mut dropped = svc.clone();
            assert!(poll_ready_now(&mut dropped).is_pending());
        }
        handle.allow(100);

        // The run of four starts again: three throttled calls, then an admitted one.
        let mut passed = Vec::new();
        for _ in 0..4 {
            let result = send_in(&mut svc, &mut handle, None, Ok(ok_response())).await;
            passed.push(result.is_ok());
        }
        assert_eq!(passed, [false, false, false, true]);
    }

    // ── Cancellation ──────────────────────────────────────────────────────────

    #[tokio::test(start_paused = true)]
    async fn cancelled_requests_do_not_open_the_circuit() {
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "},
            classifiers::errors_only(),
        );

        // Two requests the caller gives up on while the downstream is still working.
        for _ in 0..2 {
            svc.ready().await.expect("poll_ready ok");
            let call = svc.call(Request::new(()));
            let (_req, _send_response) = handle.next_request().await.expect("inner service called");
            tokio::time::timeout(Duration::from_millis(10), call)
                .await
                .expect_err("the caller gives up while the downstream is still pending");
        }

        // The cancellations did not count, so this first real failure is still admitted.
        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(err.http_status(), StatusCode::INTERNAL_SERVER_ERROR);

        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(
            err.http_status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "second failure is still the inner service"
        );

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("two real failures have opened the circuit");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    // ── Probe cancellation ────────────────────────────────────────────────────

    #[tokio::test(start_paused = true)]
    async fn cancelled_probe_hands_the_probe_to_the_next_request() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 5
            "},
            classifiers::errors_only(),
        );

        for _ in 0..5 {
            failing_call(&mut svc, &mut handle).await;
        }

        tokio::time::advance(Duration::from_secs(31)).await;

        // The probe hangs until the caller disconnects.
        svc.ready().await.expect("poll_ready ok");
        let probe = svc.call(Request::new(()));
        let (_req, _send_response) = handle
            .next_request()
            .await
            .expect("the probe reaches the inner service");
        // Dropping the probe directly keeps the clock where it is, unlike a timeout.
        drop(probe);

        // The dropped probe released its permit, so the next request probes with no time
        // advanced, and its success closes the circuit.
        let res = call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the replacement probe reaches the inner service");
        assert_eq!(res.status(), StatusCode::OK);

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_probe_leaves_the_circuit_half_open() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(
            indoc! {"
                open_duration: 30s
                consecutive_failures: 1
            "},
            classifiers::errors_only(),
        );

        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        svc.ready().await.expect("poll_ready ok");
        let probe = svc.call(Request::new(()));
        let (_req, _send_response) = handle
            .next_request()
            .await
            .expect("the probe reaches the inner service");
        drop(probe);

        // The state stays at half_open, and the transitions stop at the one that admitted
        // the probe: the drop records none.
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker.requests
          description: The number of requests processed by a circuit breaker
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: probe
                value: 1
            is_monotonic: true
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state
          description: Whether a circuit breaker is in the labelled state
          unit: "1"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 0
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: closed
                  apollo.qos.circuit_breaker.transition.to: open
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: open
                  apollo.qos.circuit_breaker.transition.to: half_open
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    // ── Ignored responses ─────────────────────────────────────────────────────

    /// Marks a response the dependency did not decide, such as one cut short by the client.
    #[derive(Clone)]
    struct NoEvidence;

    fn ignored_response() -> Response<String> {
        let mut response = response_with(StatusCode::BAD_REQUEST);
        response.extensions_mut().insert(NoEvidence);
        response
    }

    /// Ignores responses marked [`NoEvidence`] and counts 5xx as failures.
    fn evidence_aware() -> impl ClassifyResponse<Response<String>> + Clone {
        |res: &Response<String>| {
            if res.extensions().get::<NoEvidence>().is_some() {
                Outcome::Ignored
            } else if res.status().is_server_error() {
                Outcome::Failure
            } else {
                Outcome::Success
            }
        }
    }

    #[tokio::test]
    async fn ignored_response_reaches_the_caller_unchanged() {
        let (mut svc, mut handle) = make_service("{}", evidence_aware());

        let res = call_with(&mut svc, &mut handle, Ok(ignored_response()))
            .await
            .expect("inner service succeeds");
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert!(res.extensions().get::<NoEvidence>().is_some());
        assert_eq!(res.body(), "body");
    }

    #[tokio::test]
    async fn ignored_responses_leave_the_consecutive_failure_count_alone() {
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, evidence_aware());

        failing_call(&mut svc, &mut handle).await;
        // A success here would reset the count; a failure would open the circuit.
        for _ in 0..3 {
            call_with(&mut svc, &mut handle, Ok(ignored_response()))
                .await
                .expect("the circuit is still closed");
        }
        failing_call(&mut svc, &mut handle).await;

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("the two failures were consecutive");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn ignored_responses_add_no_sample_to_the_failure_rate() {
        // Only the rate can trip: it needs both slots of the window to hold failures.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                failure_rate_threshold: 1.0
                window_size: 2
                min_requests: 2
                consecutive_failures: 100
            "},
            evidence_aware(),
        );

        failing_call(&mut svc, &mut handle).await;
        // A success in the window would keep the rate below 1.0; a failure would trip it.
        for _ in 0..3 {
            call_with(&mut svc, &mut handle, Ok(ignored_response()))
                .await
                .expect("the circuit is still closed");
        }
        failing_call(&mut svc, &mut handle).await;

        let err = short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("the window holds only the two failures");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test(start_paused = true)]
    async fn errors_are_failures_even_when_the_classifier_ignores_everything() {
        let ignore_everything = |_: &Response<String>| Outcome::Ignored;
        let (mut svc, mut handle) = make_service(TRIP_ON_TWO, ignore_everything);

        // Closed: two errors open the circuit.
        for _ in 0..2 {
            failing_call(&mut svc, &mut handle).await;
        }
        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("two errors opened the circuit");

        // HalfOpen: an error from the probe reopens it.
        tokio::time::advance(Duration::from_secs(61)).await;
        failing_call(&mut svc, &mut handle).await;
        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("the failed probe reopened the circuit");
    }

    #[tokio::test(start_paused = true)]
    async fn ignored_probe_hands_the_probe_to_the_next_request() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(
            indoc! {"
                open_duration: 30s
                consecutive_failures: 1
            "},
            evidence_aware(),
        );

        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;

        call_with(&mut svc, &mut handle, Ok(ignored_response()))
            .await
            .expect("the probe reaches the inner service");

        // The next request probes with no time advanced, and holds the only probe permit.
        svc.ready().await.expect("poll_ready ok");
        let probe = svc.call(Request::new(()));
        let (_req, send_response) = handle
            .next_request()
            .await
            .expect("the replacement probe reaches the inner service");
        short_circuited_call(&mut svc, &mut handle)
            .await
            .expect_err("only one probe is in flight at a time");

        // Its success closes the circuit.
        send_response.send_response(ok_response());
        probe.await.expect("the replacement probe succeeds");
        call_with(&mut svc, &mut handle, Ok(ok_response()))
            .await
            .expect("the circuit is closed");

        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.requests",
            value: 2,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.status" = "probe"
        );
        assert_metric!(
            ctx,
            "apollo.qos.circuit_breaker.transitions",
            value: 1,
            "apollo.qos.circuit_breaker.name" = "server",
            "apollo.qos.circuit_breaker.transition.from" = "half_open",
            "apollo.qos.circuit_breaker.transition.to" = "closed"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn ignored_probe_leaves_the_circuit_half_open() {
        let ctx = TelemetryContext::new();
        let (mut svc, mut handle) = make_service(
            indoc! {"
                open_duration: 30s
                consecutive_failures: 1
            "},
            evidence_aware(),
        );

        failing_call(&mut svc, &mut handle).await;
        tokio::time::advance(Duration::from_secs(31)).await;
        call_with(&mut svc, &mut handle, Ok(ignored_response()))
            .await
            .expect("the probe reaches the inner service");

        // Exactly what a dropped probe leaves: the state stays at half_open, and the
        // transitions stop at the one that admitted the probe.
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker.requests
          description: The number of requests processed by a circuit breaker
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: probe
                value: 1
            is_monotonic: true
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state
          description: Whether a circuit breaker is in the labelled state
          unit: "1"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 0
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: closed
                  apollo.qos.circuit_breaker.transition.to: open
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.mode: enforce
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.transition.from: open
                  apollo.qos.circuit_breaker.transition.to: half_open
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    // ── poll_ready Tower contract ─────────────────────────────────────────────

    #[tokio::test]
    async fn poll_ready_is_not_called_on_inner_when_circuit_would_reject() {
        let (mut svc, mut handle) =
            make_service("consecutive_failures: 1", classifiers::errors_only());

        failing_call(&mut svc, &mut handle).await;

        // Withhold readiness from the inner service: it now parks any caller that polls it.
        handle.allow(0);

        // The open circuit must report itself ready without consulting the inner service.
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert!(
            matches!(svc.poll_ready(&mut cx), Poll::Ready(Ok(()))),
            "an open circuit must be ready even when the inner service is not"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn recovery_between_poll_ready_and_call_does_not_reach_an_unready_inner() {
        // `mock` panics on a `call` that was not preceded by a `poll_ready`, the way tower's
        // ConcurrencyLimit and Buffer do.
        let (mut svc, mut handle) = make_service(
            indoc! {"
                consecutive_failures: 1
                open_duration: 30s
            "},
            classifiers::errors_only(),
        );

        failing_call(&mut svc, &mut handle).await;

        // Circuit is open, so poll_ready skips the inner service and leaves it unready.
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert!(matches!(svc.poll_ready(&mut cx), Poll::Ready(Ok(()))));

        // open_duration elapses before `call` runs, so the circuit would now hand out a
        // probe. Dispatching it would reach an inner service that never became ready.
        tokio::time::advance(Duration::from_secs(31)).await;

        let err = svc
            .call(Request::new(()))
            .await
            .expect_err("the request must be rejected, not dispatched");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        // The probe was not consumed, so the next properly-paired request still gets one.
        let err = failing_call(&mut svc, &mut handle).await;
        assert_eq!(
            err.http_status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "the probe reached the inner service"
        );
    }
}
