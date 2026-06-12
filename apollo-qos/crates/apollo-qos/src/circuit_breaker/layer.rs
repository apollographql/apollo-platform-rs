//! Tower [`Layer`] and [`Service`] for circuit breaking.

use std::sync::{Arc, Mutex};
use std::task::Poll;

use opentelemetry::KeyValue;
use tower::{BoxError, Layer, Service};

use crate::error::QosError;
use crate::metrics::LimitCounter;

use super::state::{Circuit, Clock, Permit, SystemClock};

const SPAN_NAME: &str = "apollo.qos.circuit_breaker";
const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";
const OPEN_ATTR: &str = "apollo.qos.circuit_breaker.open";

type CircuitFuture<T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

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
/// `apollo.qos.circuit_breaker.name = <name>`. On rejection the span additionally records
/// `apollo.qos.circuit_breaker.open = true`. All requests increment the shared
/// `apollo.platform.qos.limits.requests` counter with `limit.kind = "circuit_breaker"`,
/// `limit.name = <name>`, and `limit.status = "accepted"` or `"rejected"`.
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
    counter: LimitCounter,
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
            config.min_requests.get(),
            config.failure_rate_threshold,
            config.consecutive_failures.get(),
            *config.open_duration,
        )));
        Self {
            circuit,
            counter: LimitCounter::new("circuit_breaker", name),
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
            counter: self.counter.clone(),
            clock: Arc::clone(&self.clock),
        }
    }
}

/// Service that enforces circuit breaking logic around an inner service.
pub struct CircuitBreakerService<S> {
    inner: S,
    circuit: Arc<Mutex<Circuit>>,
    counter: LimitCounter,
    clock: Arc<dyn Clock>,
}

impl<S: Clone> Clone for CircuitBreakerService<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            circuit: Arc::clone(&self.circuit),
            counter: self.counter.clone(),
            clock: Arc::clone(&self.clock),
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
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let now = self.clock.now();
        let permit = self.circuit.lock().unwrap().try_permit(now);

        match permit {
            Permit::Rejected { retry_after_secs } => {
                let guard = self.counter.request_guard();
                guard.reject();
                let response: CircuitFuture<Result<S::Response, BoxError>> = Box::pin(
                    std::future::ready(Err(QosError::CircuitOpen {
                        retry_after: retry_after_secs,
                    }
                    .into())),
                );
                self.counter.instrument(
                    response,
                    SPAN_NAME,
                    ATTR_NAME,
                    std::iter::once(KeyValue::new(OPEN_ATTR, true)),
                )
            }

            Permit::Allowed => {
                let guard = self.counter.request_guard();
                let circuit = Arc::clone(&self.circuit);
                let clock = Arc::clone(&self.clock);
                let inner_future = self.inner.call(req);

                let response: CircuitFuture<Result<S::Response, BoxError>> =
                    Box::pin(async move {
                        match inner_future.await {
                            Ok(r) => {
                                circuit.lock().unwrap().record_success();
                                drop(guard);
                                Ok(r)
                            }
                            Err(e) => {
                                let now = clock.now();
                                circuit.lock().unwrap().record_failure(now);
                                drop(guard);
                                Err(e.into())
                            }
                        }
                    });

                self.counter
                    .instrument(response, SPAN_NAME, ATTR_NAME, std::iter::empty::<KeyValue>())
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
    use apollo_opentelemetry_test::TelemetryContext;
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
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.platform.qos.limits.requests
          description: The number of requests processed by rate limiting layer
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  limit.kind: circuit_breaker
                  limit.name: server
                  limit.status: accepted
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
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.open: "true"
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.platform.qos.limits.requests
          description: The number of requests processed by rate limiting layer
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  limit.kind: circuit_breaker
                  limit.name: server
                  limit.status: accepted
                value: 2
              - attributes:
                  limit.kind: circuit_breaker
                  limit.name: server
                  limit.status: rejected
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
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
        - name: apollo.qos.circuit_breaker
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.circuit_breaker.name: server
            apollo.qos.circuit_breaker.open: "true"
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.platform.qos.limits.requests
          description: The number of requests processed by rate limiting layer
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  limit.kind: circuit_breaker
                  limit.name: server
                  limit.status: accepted
                value: 2
              - attributes:
                  limit.kind: circuit_breaker
                  limit.name: server
                  limit.status: rejected
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }
}
