//! Tower [`Layer`] and [`Service`] for circuit breaking.

use std::sync::{Arc, Mutex};
use std::task::Poll;

use apollo_opentelemetry::tower::TracedFuture;
use opentelemetry::KeyValue;
use tokio::time::Instant;
use tower::{BoxError, Layer, Service};

use crate::metrics::CircuitBreakerCounter;

use super::error::CircuitOpen;
use super::future::ResponseFuture;
use super::state::{Circuit, Permit, lock};
use super::{ClassifyFailure, STATE};

const SPAN_NAME: &str = "apollo.qos.circuit_breaker";

/// Layer that applies circuit breaking to a service.
///
/// Opens the circuit when either:
/// - The failure rate over the last `window_size` requests reaches `failure_rate_threshold`,
///   once at least `min_requests` have been seen; or
/// - `consecutive_failures` consecutive failures occur without an intervening success.
///
/// The consecutive-failures path catches hard failures immediately, before a full rate window
/// fills. Both paths honour `open_duration`: once open, the circuit stays open for that
/// duration, then allows a single probe. A successful probe closes the circuit; a failed probe
/// resets the timer and keeps it open.
///
/// # Cancellation
///
/// Dropping a request before the inner service responds records no outcome: a client
/// disconnect says nothing about the dependency. Dropping a half-open probe ends that trial,
/// so the circuit reopens and the next probe follows `open_duration` later.
///
/// A timeout has to sit inside this layer to count. [`TimeoutLayer`] then completes with an
/// error, and an error is a failure. A timeout outside this layer drops the request instead.
///
/// # Observability
///
/// Every request opens an `apollo.qos.circuit_breaker` span carrying
/// `apollo.qos.circuit_breaker.name = <name>` and `apollo.qos.circuit_breaker.state`
/// (`"closed"`, `"open"`, or `"half_open"`). All requests increment the
/// `apollo.qos.circuit_breaker.requests` counter with `apollo.qos.circuit_breaker.name = <name>`
/// and `apollo.qos.circuit_breaker.status` (`"accepted"`, `"rejected"`, or `"probe"`).
///
/// The `apollo.qos.circuit_breaker.state` up-down counter reports `1` for the state the circuit
/// is in and `0` for the other two, under the same `apollo.qos.circuit_breaker.state` attribute
/// the span carries. Each transition also increments the
/// `apollo.qos.circuit_breaker.state.transitions` counter and adds an
/// `apollo.qos.circuit_breaker.state.changed` event to the active span.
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
/// Inbound server stacks are supported, but [`ConcurrencyLimitLayer`] covers most of the same
/// ground for incoming traffic. Reach for the circuit breaker inbound only when you specifically
/// need rate-of-failure semantics rather than a cap on in-flight requests.
///
/// See the [module documentation](crate::circuit_breaker) for a worked example.
///
/// [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
/// [`TimeoutLayer`]: crate::timeout::TimeoutLayer
/// [`ConcurrencyLimitLayer`]: crate::concurrency_limit::ConcurrencyLimitLayer
#[derive(Clone)]
pub struct CircuitBreakerLayer<C> {
    circuit: Arc<Mutex<Circuit>>,
    counter: CircuitBreakerCounter,
    classifier: C,
}

impl<C> CircuitBreakerLayer<C> {
    /// Create a circuit breaker layer.
    ///
    /// `name` tags metrics and spans — use a name that identifies the downstream service
    /// being protected, such as `"products"`, `"reviews"` or `"upstream"`.
    ///
    /// `classifier` decides which successful responses still count as failures. A tower `Err`
    /// from the inner service always counts. Pass
    /// [`classifiers::http_server_errors`](super::classifiers::http_server_errors) to trip on
    /// 5xx responses, [`classifiers::errors_only`](super::classifiers::errors_only) to trip
    /// only on errors, or any `Fn(&Response) -> bool`.
    ///
    /// All services built from this layer share the same circuit state. Every state reads `0`
    /// once every layer and service built from it has been dropped.
    pub fn new(name: &str, config: super::CircuitBreakerConfig, classifier: C) -> Self {
        Self {
            circuit: Arc::new(Mutex::new(Circuit::new(name, &config))),
            counter: CircuitBreakerCounter::new(name),
            classifier,
        }
    }
}

impl<C: Clone, S> Layer<S> for CircuitBreakerLayer<C> {
    type Service = CircuitBreakerService<C, S>;

    fn layer(&self, inner: S) -> Self::Service {
        CircuitBreakerService {
            inner,
            circuit: Arc::clone(&self.circuit),
            counter: self.counter.clone(),
            classifier: self.classifier.clone(),
            inner_ready: false,
        }
    }
}

/// Service that rejects requests while the circuit is open, built by [`CircuitBreakerLayer`].
///
/// Rejections surface as an error carrying `503 Service Unavailable`; every other request is
/// passed to the inner service and its outcome recorded against the circuit.
pub struct CircuitBreakerService<C, S> {
    inner: S,
    circuit: Arc<Mutex<Circuit>>,
    counter: CircuitBreakerCounter,
    classifier: C,
    /// Whether the last `poll_ready` obtained readiness from the inner service.
    inner_ready: bool,
}

impl<C: Clone, S: Clone> Clone for CircuitBreakerService<C, S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            circuit: Arc::clone(&self.circuit),
            counter: self.counter.clone(),
            classifier: self.classifier.clone(),
            inner_ready: false,
        }
    }
}

impl<C, S, Req> Service<Req> for CircuitBreakerService<C, S>
where
    C: ClassifyFailure<S::Response> + Clone,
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
        // The circuit may recover between here and `call`, so `call` rejects whenever this
        // flag is unset rather than dispatching to an inner service that never became
        // ready — the pairing the Tower contract requires, and which services like
        // ConcurrencyLimit panic on when it is broken.
        if lock(&self.circuit).would_reject(Instant::now()) {
            self.inner_ready = false;
            return Poll::Ready(Ok(()));
        }
        self.inner_ready = match self.inner.poll_ready(cx) {
            Poll::Pending => return Poll::Pending,
            Poll::Ready(Ok(())) => true,
            Poll::Ready(Err(err)) => return Poll::Ready(Err(err.into())),
        };
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let now = Instant::now();
        let inner_ready = std::mem::replace(&mut self.inner_ready, false);
        let (permit, state_str, state_change) = {
            let mut circuit = lock(&self.circuit);
            let permit = if inner_ready {
                circuit.try_permit(now)
            } else {
                circuit.reject(now)
            };
            let state_str = circuit.state().as_str();
            (permit, state_str, circuit.take_state_change())
        };

        self.counter.record(&permit);

        let response = match permit {
            Permit::Rejected { retry_after_secs } => {
                ResponseFuture::rejected(CircuitOpen::new(retry_after_secs).into(), state_change)
            }
            // Both reach the inner service and have their outcome recorded; the counter
            // still separates them, under status "accepted" and "probe".
            Permit::Allowed(generation) | Permit::Probe(generation) => ResponseFuture::recorded(
                self.inner.call(req),
                Arc::clone(&self.circuit),
                self.classifier.clone(),
                generation,
                state_change,
            ),
        };

        self.counter.instrument(
            response,
            SPAN_NAME,
            std::iter::once(KeyValue::new(STATE, state_str)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_breaker::classifiers;
    use crate::circuit_breaker::is_circuit_open;
    use crate::circuit_breaker::parse_config as parse;
    use crate::error::QosError;
    use apollo_errors::HeapErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};
    use http::{Request, Response, StatusCode, header};
    use indoc::indoc;
    use std::sync::Arc;
    use std::task::{Context, Waker};
    use std::time::Duration;
    use tower::{ServiceBuilder, ServiceExt as _};
    use tower_test::mock;

    fn make_service(
        yaml: &str,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(
            tower::service_fn(async |_req: Request<()>| {
                Ok::<_, BoxError>(Response::new("ok".to_string()))
            }),
        )
    }

    /// Service whose inner call always fails with `RateLimitKeyMissing` (HTTP 500), so tests can
    /// tell an inner failure apart from a circuit-open rejection (HTTP 503).
    fn make_failing_service(
        yaml: &str,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(
            tower::service_fn(async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
            }),
        )
    }

    /// Service whose inner call always succeeds with `status`, wrapped with `classifier`.
    fn make_status_service<C>(
        yaml: &str,
        status: StatusCode,
        classifier: C,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone
    where
        C: ClassifyFailure<Response<String>> + Clone + Send + 'static,
    {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::new("server", config, classifier).layer(tower::service_fn(
            move |_req: Request<()>| async move {
                Ok::<_, BoxError>(
                    Response::builder()
                        .status(status)
                        .body("body".to_string())
                        .expect("valid response"),
                )
            },
        ))
    }

    // ── Inner service bounds ──────────────────────────────────────────────────

    #[tokio::test]
    async fn wraps_a_service_that_is_neither_clone_nor_send() {
        // The sibling QoS layers require only `Service<Req>` and `Error: Into<BoxError>`.
        // A boxed response future would force `Clone + Send + 'static` on the inner service.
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
        let service = make_status_service(
            TRIP_ON_TWO,
            StatusCode::BAD_GATEWAY,
            classifiers::http_server_errors(),
        );

        // The inner service returns Ok, so only the classifier can trip the circuit.
        for _ in 0..2 {
            let res = service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect("inner service succeeds");
            assert_eq!(
                res.status(),
                StatusCode::BAD_GATEWAY,
                "the classified response reaches the caller unchanged"
            );
        }

        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("two classified failures should have opened the circuit");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn errors_only_ignores_server_error_responses() {
        let service = make_status_service(
            TRIP_ON_TWO,
            StatusCode::BAD_GATEWAY,
            classifiers::errors_only(),
        );

        for _ in 0..5 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect("inner service succeeds");
        }

        let res = service
            .oneshot(Request::new(()))
            .await
            .expect("circuit stays closed when only errors count");
        assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    }

    #[tokio::test]
    async fn http_server_errors_leaves_success_responses_alone() {
        let service = make_status_service(
            TRIP_ON_TWO,
            StatusCode::OK,
            classifiers::http_server_errors(),
        );

        for _ in 0..5 {
            let res = service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect("inner service succeeds");
            assert_eq!(res.status(), StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn custom_closure_classifier_trips_the_circuit() {
        let service = make_status_service(
            TRIP_ON_TWO,
            StatusCode::IM_A_TEAPOT,
            |res: &Response<String>| res.status() == StatusCode::IM_A_TEAPOT,
        );

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect("inner service succeeds");
        }

        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("the closure classified both responses as failures");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    // ── Layer behaviour ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_passes_through() {
        let service = make_service(indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 10
                consecutive_failures: 10
            "});

        let res = service
            .oneshot(Request::new(()))
            .await
            .expect("request should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn circuit_trips_on_consecutive_failures() {
        // failure_rate_threshold: 1.0 and min_requests: 100 ensure the rate-based trip won't
        // fire within the first few calls. consecutive_failures: 2 trips after 2 failures.
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "});

        // First two calls hit the inner service and fail — consecutive count reaches threshold.
        for _ in 0..2 {
            let err = service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
            // Inner service errors propagate as-is (HTTP 500), not as circuit-open (503).
            assert_eq!(
                err.http_status(),
                StatusCode::INTERNAL_SERVER_ERROR,
                "inner errors before circuit trip should propagate unchanged"
            );
        }

        // Third call is rejected by the circuit breaker.
        let err = service
            .oneshot(Request::new(()))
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
        let service = make_failing_service("consecutive_failures: 1");

        let from_dependency = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("inner service always fails");
        assert!(
            !is_circuit_open(&*from_dependency),
            "the dependency failed; the circuit rejected nothing"
        );

        let rejected = service
            .oneshot(Request::new(()))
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

        let service = make_failing_service("consecutive_failures: 1");
        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("inner service always fails");
        let rejected = service
            .oneshot(Request::new(()))
            .await
            .expect_err("one failure should have tripped the circuit");

        assert!(is_circuit_open(&Wrapper(rejected)));
    }

    /// The rejection carries how long the circuit will keep turning requests away, so a caller can
    /// tell its own client when to come back rather than repeating the guess.
    #[tokio::test]
    async fn a_rejection_carries_how_long_the_circuit_stays_open() {
        let service = make_failing_service(indoc! {"
                open_duration: 45s
                consecutive_failures: 1
            "});

        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("inner service always fails");
        let rejected = service
            .oneshot(Request::new(()))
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
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 60s
                consecutive_failures: 10
            "});

        // Two calls fill the window at 100% failure rate, tripping the circuit.
        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test(start_paused = true)]
    async fn circuit_recovers_after_open_duration() {
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 2
            "});

        // Trip the circuit via consecutive failures.
        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }
        let err = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open immediately");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        // Advance clock past open_duration.
        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe reaches the inner service (500), not the circuit breaker (503).
        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("probe reaches inner service and fails");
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
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 30s
                consecutive_failures: 10
            "});

        // Trip the rate-based circuit.
        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }
        let err = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open immediately");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe reaches inner service (500), not circuit (503).
        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("probe reaches inner service and fails");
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

        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(CircuitBreakerLayer::new(
                "server",
                config,
                classifiers::errors_only(),
            ))
            .service(tower::service_fn(async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::Overloaded.into())
            }));

        // Trip the consecutive-failures circuit.
        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect("ErrorLayer converts inner errors to responses");
        }

        let res = service
            .oneshot(Request::new(()))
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

        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(CircuitBreakerLayer::new(
                "server",
                config,
                classifiers::errors_only(),
            ))
            .service(tower::service_fn(async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
            }));

        // One failure opens the circuit.
        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect("ErrorLayer converts the inner error to a response");

        tokio::time::advance(Duration::from_millis(45_500)).await;

        let res = service
            .oneshot(Request::new(()))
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
        let failing = layer
            .clone()
            .layer(tower::service_fn(async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
            }));
        let healthy = layer.layer(tower::service_fn(async |_req: Request<()>| {
            Ok::<_, BoxError>(Response::new("ok".to_string()))
        }));

        for _ in 0..2 {
            failing
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        let err = healthy
            .oneshot(Request::new(()))
            .await
            .expect_err("the circuit tripped by the other service rejects this one too");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    // ── Observability ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        let service = make_service("{}");
        let res = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect("request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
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
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 1
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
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
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "});

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open");

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
          events:
            - name: apollo.qos.circuit_breaker.state.changed
              attributes:
                apollo.qos.circuit_breaker.name: server
                apollo.qos.circuit_breaker.state.from: closed
                apollo.qos.circuit_breaker.state.to: open
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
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
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 2
              - attributes:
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
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 1
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state.from: closed
                  apollo.qos.circuit_breaker.state.to: open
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
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 0.5
                min_requests: 2
                open_duration: 60s
                consecutive_failures: 10
            "});

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open");

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.state: closed
          events:
            - name: apollo.qos.circuit_breaker.state.changed
              attributes:
                apollo.qos.circuit_breaker.name: server
                apollo.qos.circuit_breaker.state.from: closed
                apollo.qos.circuit_breaker.state.to: open
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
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
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.status: accepted
                value: 2
              - attributes:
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
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: closed
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: half_open
                value: 0
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state: open
                value: 1
            is_monotonic: false
            temporality: Cumulative
        - name: apollo.qos.circuit_breaker.state.transitions
          description: Number of circuit breaker state transitions
          unit: "{transition}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                  apollo.qos.circuit_breaker.state.from: closed
                  apollo.qos.circuit_breaker.state.to: open
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn dropping_every_service_zeroes_the_state_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 2 so the circuit is open by the time it is dropped.
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "});

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }
        drop(service);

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
        let service = make_failing_service(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 2
            "});

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }
        // Circuit is now open.
        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("circuit should be open");

        tokio::time::advance(Duration::from_secs(31)).await;

        // Probe: reaches inner service, which still fails (500 not 503).
        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("probe reaches inner service and fails");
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

    // ── Cancellation ──────────────────────────────────────────────────────────

    #[tokio::test(start_paused = true)]
    async fn cancelled_requests_do_not_open_the_circuit() {
        use std::sync::atomic::{AtomicU32, Ordering};

        let calls = Arc::new(AtomicU32::new(0));
        let config = parse(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 60s
                consecutive_failures: 2
            "})
        .expect("valid config");

        // The first two calls hang until the caller gives up. Later calls fail for real.
        let service = CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(
            tower::service_fn({
                let calls = Arc::clone(&calls);
                move |_req: Request<()>| {
                    let n = calls.fetch_add(1, Ordering::Relaxed);
                    async move {
                        if n < 2 {
                            std::future::pending::<Result<Response<String>, BoxError>>().await
                        } else {
                            Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
                        }
                    }
                }
            }),
        );

        for _ in 0..2 {
            tokio::time::timeout(
                Duration::from_millis(10),
                service.clone().oneshot(Request::new(())),
            )
            .await
            .expect_err("the caller gives up while the downstream is still pending");
        }

        // The cancellations did not count, so this first real failure is still admitted.
        let err = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("inner service fails");
        assert_eq!(err.http_status(), StatusCode::INTERNAL_SERVER_ERROR);

        let err = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("second failure is still the inner service");
        assert_eq!(err.http_status(), StatusCode::INTERNAL_SERVER_ERROR);

        let err = service
            .oneshot(Request::new(()))
            .await
            .expect_err("two real failures have opened the circuit");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            4,
            "the rejection never called inner"
        );
    }

    // ── Probe cancellation ────────────────────────────────────────────────────

    #[tokio::test(start_paused = true)]
    async fn cancelled_probe_reopens_the_circuit_instead_of_handing_on_the_slot() {
        use std::sync::atomic::{AtomicU32, Ordering};

        let call_count = Arc::new(AtomicU32::new(0));
        let config = parse(indoc! {"
                failure_rate_threshold: 1.0
                min_requests: 100
                open_duration: 30s
                consecutive_failures: 5
            "})
        .expect("valid config");

        let service = CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(
            tower::service_fn({
                let count = Arc::clone(&call_count);
                move |_: Request<()>| {
                    let n = count.fetch_add(1, Ordering::Relaxed);
                    async move {
                        // Calls 0-4 trip the circuit. Call 5 is the probe: it hangs until
                        // the caller disconnects. The downstream has recovered by call 6.
                        match n {
                            0..=4 => Err::<Response<String>, BoxError>(
                                QosError::RateLimitKeyMissing.into(),
                            ),
                            5 => std::future::pending().await,
                            _ => Ok(Response::new("ok".to_string())),
                        }
                    }
                }
            }),
        );

        for _ in 0..5 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service fails");
        }

        tokio::time::advance(Duration::from_secs(31)).await;

        tokio::time::timeout(
            Duration::from_millis(10),
            service.clone().oneshot(Request::new(())),
        )
        .await
        .expect_err("the probe is dropped before it reports");

        // The dropped probe ended the trial rather than passing the slot on, so a client
        // that reconnects immediately is turned away instead of reaching the downstream.
        let err = service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("the circuit is open again");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            call_count.load(Ordering::Relaxed),
            6,
            "the rejection never called inner"
        );

        // The next probe follows open_duration later, and its success closes the circuit.
        tokio::time::advance(Duration::from_secs(31)).await;
        let res = service
            .oneshot(Request::new(()))
            .await
            .expect("the replacement probe succeeds");
        assert_eq!(res.status(), StatusCode::OK);
    }

    // ── poll_ready Tower contract ─────────────────────────────────────────────

    /// Drives one properly-paired request through `svc`, failing it at the inner mock, and
    /// returns the error the caller sees.
    async fn failing_call<S>(
        svc: &mut S,
        handle: &mut mock::Handle<Request<()>, Response<String>>,
    ) -> BoxError
    where
        S: Service<Request<()>, Response = Response<String>, Error = BoxError>,
    {
        svc.ready().await.expect("poll_ready ok");
        let call = svc.call(Request::new(()));
        let (_req, send_response) = handle.next_request().await.expect("inner service called");
        send_response.send_error(QosError::RateLimitKeyMissing);
        call.await.expect_err("inner service fails")
    }

    #[tokio::test]
    async fn poll_ready_is_not_called_on_inner_when_circuit_would_reject() {
        let (inner, mut handle) = mock::pair::<Request<()>, Response<String>>();
        let config = parse("consecutive_failures: 1").expect("valid config");

        let mut svc =
            CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(inner);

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
        let (inner, mut handle) = mock::pair::<Request<()>, Response<String>>();
        let config = parse(indoc! {"
                consecutive_failures: 1
                open_duration: 30s
            "})
        .expect("valid config");

        let mut svc =
            CircuitBreakerLayer::new("server", config, classifiers::errors_only()).layer(inner);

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
