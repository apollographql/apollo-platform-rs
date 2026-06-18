//! Tower [`Layer`] and [`Service`] for circuit breaking.

use std::sync::{Arc, Mutex};
use std::task::Poll;

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use tower::{BoxError, Layer, Service};

use crate::error::QosError;
use crate::metrics::SpanInstrumenter;

use super::state::{Circuit, Clock, Permit, SystemClock};

const SPAN_NAME: &str = "apollo.qos.circuit_breaker";
const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";
const STATE_ATTR: &str = "apollo.qos.circuit_breaker.state";
const STATUS_ATTR: &str = "apollo.qos.circuit_breaker.status";

type CircuitFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

/// Layer that applies circuit breaking to a service.
///
/// Opens the circuit when either:
/// - The failure rate over the sliding window exceeds `failure_rate_threshold`, once at least
///   `min_requests` have been seen; or
/// - `consecutive_failures` consecutive failures occur without an intervening success.
///
/// The consecutive-failures path catches hard failures immediately, before a full rate window
/// fills. Both paths honour `open_duration`: once open, the circuit stays open for that
/// duration, then allows a single probe. A successful probe closes the circuit; a failed probe
/// resets the timer and keeps it open.
///
/// # Observability
///
/// Every request opens an `apollo.qos.circuit_breaker` span carrying
/// `apollo.qos.circuit_breaker.name = <name>` and `apollo.qos.circuit_breaker.state`
/// (`"closed"`, `"open"`, or `"half_open"`). All requests increment the
/// `apollo.qos.circuit_breaker.requests` counter with `apollo.qos.circuit_breaker.name = <name>`
/// and `apollo.qos.circuit_breaker.status` (`"accepted"`, `"rejected"`, or `"probe"`).
///
/// State transitions update the `apollo.qos.circuit_breaker.state` gauge (0=closed, 1=half_open,
/// 2=open), increment the `apollo.qos.circuit_breaker.state.transitions` counter, and add an
/// `apollo.qos.circuit_breaker.state.changed` event to the active span.
///
/// # Layer placement
///
/// Place this layer close to the front of your service stack, after the apollo-errors
/// [`ErrorLayer`]. When the circuit is open, rejected requests return `503 Service Unavailable`.
///
/// # Example
///
/// ```rust
/// use apollo_errors::tower_http::ErrorLayer;
/// use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer};
/// use http::Request;
/// use tower::ServiceBuilder;
///
/// let config: CircuitBreakerConfig =
///     apollo_configuration::parse_yaml("{}", &Default::default()).unwrap();
///
/// let service = tower::service_fn(async |_req: Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
/// });
///
/// let service = ServiceBuilder::new()
///     .layer(ErrorLayer::new())
///     .layer(CircuitBreakerLayer::new("upstream", config))
///     .service(service);
/// ```
///
/// [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
#[derive(Clone)]
pub struct CircuitBreakerLayer {
    circuit: Arc<Mutex<Circuit>>,
    span_instrumenter: SpanInstrumenter,
    name: Arc<str>,
    requests_counter: Counter<u64>,
    clock: Arc<dyn Clock>,
}

impl CircuitBreakerLayer {
    /// Create a circuit breaker layer.
    ///
    /// `name` tags metrics and spans — use a name that identifies the downstream service
    /// being protected, such as `"subgraph"` or `"upstream"`.
    ///
    /// All services built from this layer share the same circuit state.
    pub fn new(name: &str, config: super::CircuitBreakerConfig) -> Self {
        Self::with_clock(name, config, Arc::new(SystemClock))
    }

    pub(crate) fn with_clock(
        name: &str,
        config: super::CircuitBreakerConfig,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let circuit = Arc::new(Mutex::new(Circuit::new(
            name,
            config.min_requests.get(),
            config.failure_rate_threshold,
            config.consecutive_failures.get(),
            *config.open_duration,
        )));
        let requests_counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.qos.circuit_breaker.requests")
                .with_description("Number of requests processed by the circuit breaker")
                .with_unit("{request}")
                .build();
        let name_arc = Arc::from(name);
        Self {
            circuit,
            span_instrumenter: SpanInstrumenter::new(name),
            name: name_arc,
            requests_counter,
            clock,
        }
    }
}

impl<S> Layer<S> for CircuitBreakerLayer {
    type Service = CircuitBreakerService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        CircuitBreakerService {
            inner,
            circuit: Arc::clone(&self.circuit),
            span_instrumenter: self.span_instrumenter.clone(),
            name: Arc::clone(&self.name),
            requests_counter: self.requests_counter.clone(),
            clock: Arc::clone(&self.clock),
        }
    }
}

/// Service that enforces circuit breaking logic around an inner service.
pub struct CircuitBreakerService<S> {
    inner: S,
    circuit: Arc<Mutex<Circuit>>,
    span_instrumenter: SpanInstrumenter,
    name: Arc<str>,
    requests_counter: Counter<u64>,
    clock: Arc<dyn Clock>,
}

impl<S: Clone> Clone for CircuitBreakerService<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            circuit: Arc::clone(&self.circuit),
            span_instrumenter: self.span_instrumenter.clone(),
            name: Arc::clone(&self.name),
            requests_counter: self.requests_counter.clone(),
            clock: Arc::clone(&self.clock),
        }
    }
}

/// Resets the circuit to Open if a probe future is dropped without completing.
///
/// Dropped futures (client disconnect, timeout cancellation) must not leave
/// `probe_in_flight = true` permanently, which would wedge the circuit in HalfOpen
/// and reject every subsequent request with no recovery path.
struct ProbeGuard {
    circuit: Arc<Mutex<Circuit>>,
    clock: Arc<dyn Clock>,
    completed: bool,
}

impl Drop for ProbeGuard {
    fn drop(&mut self) {
        if !self.completed {
            let now = self.clock.now();
            self.circuit.lock().unwrap().record_failure(now);
        }
    }
}

impl<S, Req> Service<Req> for CircuitBreakerService<S>
where
    S: Service<Req> + Clone + Send + 'static,
    S::Response: Send + 'static,
    S::Error: Into<BoxError> + Send + 'static,
    S::Future: Send + 'static,
    Req: Send + 'static,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future =
        apollo_opentelemetry::tower::TracedFuture<CircuitFuture<Result<S::Response, BoxError>>>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        // Skip acquiring inner-service readiness for requests that will be fast-failed.
        // Inner services backed by a semaphore (e.g. ConcurrencyLimit) issue a permit in
        // poll_ready and expect exactly one paired call(); skipping the pairing leaks the
        // permit and exhausts capacity.
        if self.circuit.lock().unwrap().would_reject(self.clock.now()) {
            return Poll::Ready(Ok(()));
        }
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let now = self.clock.now();
        let (permit, state_str) = {
            let mut circuit = self.circuit.lock().unwrap();
            let permit = circuit.try_permit(now);
            let state_str = circuit.state().as_str();
            (permit, state_str)
        };

        let status = match &permit {
            Permit::Rejected { .. } => "rejected",
            Permit::Allowed => "accepted",
            Permit::Probe => "probe",
        };
        self.requests_counter.add(
            1,
            &[
                KeyValue::new(ATTR_NAME, self.name.clone()),
                KeyValue::new(STATUS_ATTR, status),
            ],
        );

        match permit {
            Permit::Rejected { retry_after_secs } => {
                let response: CircuitFuture<Result<S::Response, BoxError>> =
                    Box::pin(std::future::ready(Err(QosError::CircuitOpen {
                        retry_after: retry_after_secs,
                    }
                    .into())));
                self.span_instrumenter.instrument(
                    response,
                    SPAN_NAME,
                    ATTR_NAME,
                    std::iter::once(KeyValue::new(STATE_ATTR, state_str)),
                )
            }

            Permit::Allowed => {
                let circuit = Arc::clone(&self.circuit);
                let clock = Arc::clone(&self.clock);
                let inner_future = self.inner.call(req);

                let response: CircuitFuture<Result<S::Response, BoxError>> = Box::pin(async move {
                    match inner_future.await {
                        Ok(r) => {
                            circuit.lock().unwrap().record_success();
                            Ok(r)
                        }
                        Err(e) => {
                            let now = clock.now();
                            circuit.lock().unwrap().record_failure(now);
                            Err(e.into())
                        }
                    }
                });

                self.span_instrumenter.instrument(
                    response,
                    SPAN_NAME,
                    ATTR_NAME,
                    std::iter::once(KeyValue::new(STATE_ATTR, state_str)),
                )
            }

            Permit::Probe => {
                let circuit = Arc::clone(&self.circuit);
                let clock = Arc::clone(&self.clock);
                let inner_future = self.inner.call(req);

                let response: CircuitFuture<Result<S::Response, BoxError>> = Box::pin(async move {
                    let mut guard = ProbeGuard {
                        circuit: Arc::clone(&circuit),
                        clock: Arc::clone(&clock),
                        completed: false,
                    };
                    let result = inner_future.await;
                    // Mark completed before record_* calls so the guard's drop is a
                    // no-op when the future resolves normally. There is no await after
                    // this point, so the future cannot be dropped between here and the
                    // end of the block.
                    guard.completed = true;
                    match result {
                        Ok(r) => {
                            circuit.lock().unwrap().record_success();
                            Ok(r)
                        }
                        Err(e) => {
                            let now = clock.now();
                            circuit.lock().unwrap().record_failure(now);
                            Err(e.into())
                        }
                    }
                });

                self.span_instrumenter.instrument(
                    response,
                    SPAN_NAME,
                    ATTR_NAME,
                    std::iter::once(KeyValue::new(STATE_ATTR, state_str)),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_breaker::state::ManualClock;
    use apollo_configuration::ParseYamlOptions;
    use apollo_errors::HeapErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};
    use http::{Request, Response, StatusCode};
    use std::time::Duration;
    use tower::{ServiceBuilder, ServiceExt as _};

    fn parse(
        yaml: &str,
    ) -> Result<super::super::CircuitBreakerConfig, apollo_configuration::ConfigError> {
        apollo_configuration::parse_yaml(yaml, &ParseYamlOptions::default())
    }

    fn make_service(
        yaml: &str,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::new("server", config).layer(tower::service_fn(
            async |_req: Request<()>| Ok::<_, BoxError>(Response::new("ok".to_string())),
        ))
    }

    fn make_failing_service(
        yaml: &str,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        // Use RateLimitKeyMissing (HTTP 500) as the inner service error so tests can
        // distinguish it from circuit-open rejections (HTTP 503).
        CircuitBreakerLayer::new("server", config).layer(tower::service_fn(
            async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
            },
        ))
    }

    fn make_failing_service_with_clock(
        yaml: &str,
        clock: Arc<dyn Clock>,
    ) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::with_clock("server", config, clock).layer(tower::service_fn(
            async |_req: Request<()>| {
                Err::<Response<String>, BoxError>(QosError::RateLimitKeyMissing.into())
            },
        ))
    }

    // ── Layer behaviour ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_passes_through() {
        let service = make_service(
            r#"
            failure_rate_threshold: 0.5
            min_requests: 10
            consecutive_failures: 10
        "#,
        );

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
        let service = make_failing_service(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#,
        );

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

    #[tokio::test]
    async fn circuit_trips_on_failure_rate() {
        // consecutive_failures: 10 ensures consecutive trip won't fire before the rate trip.
        // With min_requests: 2 and failure_rate_threshold: 0.5, two failures (100% rate) trips.
        let service = make_failing_service(
            r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 60s
            consecutive_failures: 10
        "#,
        );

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

    #[tokio::test]
    async fn circuit_recovers_after_open_duration() {
        let clock = Arc::new(ManualClock::new());
        let service = make_failing_service_with_clock(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 30s
            consecutive_failures: 2
        "#,
            Arc::clone(&clock) as Arc<dyn Clock>,
        );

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
        clock.advance(Duration::from_secs(31));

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

    #[tokio::test]
    async fn rate_based_circuit_recovers_after_open_duration() {
        // consecutive_failures: 10 prevents the consecutive path from firing.
        // min_requests: 2 and failure_rate_threshold: 0.5 trip after 2 failures.
        let clock = Arc::new(ManualClock::new());
        let service = make_failing_service_with_clock(
            r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 30s
            consecutive_failures: 10
        "#,
            Arc::clone(&clock) as Arc<dyn Clock>,
        );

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

        clock.advance(Duration::from_secs(31));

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
        let config = parse(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#,
        )
        .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(CircuitBreakerLayer::new("server", config))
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

    // ── Observability ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        let service = make_service("{}");
        let res = service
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
          description: Number of requests processed by the circuit breaker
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
        "#);
    }

    #[tokio::test]
    async fn rejected_request_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 2 so the circuit trips after 2 failures.
        let service = make_failing_service(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#,
        );

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        service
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
          description: Number of requests processed by the circuit breaker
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
          data:
            type: Gauge
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                value: 2
        - name: apollo.qos.circuit_breaker.state.transitions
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
        let service = make_failing_service(
            r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 60s
            consecutive_failures: 10
        "#,
        );

        for _ in 0..2 {
            service
                .clone()
                .oneshot(Request::new(()))
                .await
                .expect_err("inner service always fails");
        }

        service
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
          description: Number of requests processed by the circuit breaker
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
          data:
            type: Gauge
            data_points:
              - attributes:
                  apollo.qos.circuit_breaker.name: server
                value: 2
        - name: apollo.qos.circuit_breaker.state.transitions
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
    async fn probe_request_emits_probe_status_and_half_open_state() {
        let ctx = TelemetryContext::new();

        let clock = Arc::new(ManualClock::new());
        // Trip circuit via consecutive failures, then advance past open_duration.
        let service = make_failing_service_with_clock(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 30s
            consecutive_failures: 2
        "#,
            Arc::clone(&clock) as Arc<dyn Clock>,
        );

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

        clock.advance(Duration::from_secs(31));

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

    // ── ProbeGuard ────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn cancelled_probe_does_not_permanently_wedge_circuit() {
        use std::sync::atomic::{AtomicU32, Ordering};

        let clock = Arc::new(ManualClock::new());
        let call_count = Arc::new(AtomicU32::new(0));
        let config = parse(
            r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 30s
            consecutive_failures: 1
        "#,
        )
        .expect("valid config");

        let service =
            CircuitBreakerLayer::with_clock("server", config, Arc::clone(&clock) as Arc<dyn Clock>)
                .layer(tower::service_fn({
                    let count = Arc::clone(&call_count);
                    move |_: Request<()>| {
                        let n = count.fetch_add(1, Ordering::Relaxed);
                        async move {
                            match n {
                                // First call: fail to trip the circuit.
                                0 => Err::<Response<String>, BoxError>(
                                    QosError::RateLimitKeyMissing.into(),
                                ),
                                // Second call (probe #1): hang to simulate a client that disconnects.
                                1 => std::future::pending().await,
                                // Third call (probe #2): succeed so the circuit closes.
                                _ => Ok(Response::new("ok".to_string())),
                            }
                        }
                    }
                }));

        // Trip via one consecutive failure.
        service
            .clone()
            .oneshot(Request::new(()))
            .await
            .expect_err("inner service fails");

        // Advance past open_duration to allow a probe.
        clock.advance(Duration::from_secs(31));

        // Issue probe #1 but cancel it before it completes. Without ProbeGuard this
        // permanently wedges the circuit in HalfOpen (probe_in_flight stays true forever).
        let _ = tokio::time::timeout(
            Duration::from_millis(10),
            service.clone().oneshot(Request::new(())),
        )
        .await;

        // ProbeGuard should have called record_failure, returning the circuit to Open.
        // Advance past open_duration again so a second probe is allowed.
        clock.advance(Duration::from_secs(31));

        // Probe #2: the inner service succeeds, which closes the circuit.
        // If the circuit were permanently wedged in HalfOpen this would return a 503.
        let res = service
            .oneshot(Request::new(()))
            .await
            .expect("circuit recovered: probe succeeds and circuit closes");
        assert_eq!(res.status(), StatusCode::OK);
    }

    // ── poll_ready Tower contract ─────────────────────────────────────────────

    #[tokio::test]
    async fn poll_ready_is_not_called_on_inner_when_circuit_would_reject() {
        // An inner service that records whether poll_ready was called.
        // The circuit breaker must skip it when the circuit is open.
        #[derive(Clone)]
        struct TrackingService(Arc<std::sync::atomic::AtomicBool>);

        impl Service<Request<()>> for TrackingService {
            type Response = Response<String>;
            type Error = BoxError;
            type Future = std::future::Ready<Result<Self::Response, Self::Error>>;

            fn poll_ready(
                &mut self,
                _cx: &mut std::task::Context<'_>,
            ) -> Poll<Result<(), Self::Error>> {
                self.0.store(true, std::sync::atomic::Ordering::Relaxed);
                Poll::Ready(Ok(()))
            }

            fn call(&mut self, _req: Request<()>) -> Self::Future {
                std::future::ready(Err(QosError::RateLimitKeyMissing.into()))
            }
        }

        let clock = Arc::new(ManualClock::new());
        let poll_ready_called = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let config = parse("consecutive_failures: 1").expect("valid");

        let mut svc =
            CircuitBreakerLayer::with_clock("server", config, Arc::clone(&clock) as Arc<dyn Clock>)
                .layer(TrackingService(Arc::clone(&poll_ready_called)));

        // Trip the circuit via one consecutive failure.
        svc.ready().await.expect("poll_ready ok when closed");
        svc.call(Request::new(()))
            .await
            .expect_err("inner fails, circuit trips");

        // Circuit is now open. Reset the tracker.
        poll_ready_called.store(false, std::sync::atomic::Ordering::Relaxed);

        // poll_ready should return Ready immediately without touching the inner service.
        use std::future::poll_fn;
        let result = poll_fn(|cx| svc.poll_ready(cx)).await;
        assert!(result.is_ok());
        assert!(
            !poll_ready_called.load(std::sync::atomic::Ordering::Relaxed),
            "inner poll_ready must not be called when circuit is open"
        );
    }
}
