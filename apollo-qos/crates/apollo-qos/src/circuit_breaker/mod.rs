//! Provides a circuit breaking tower layer.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::Poll;
use std::time::Instant;

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;
use opentelemetry::KeyValue;
use opentelemetry::trace::TraceContextExt as _;
use tower::{BoxError, Layer, Service};
use tower_resilience_circuitbreaker::{
    CircuitBreaker,
    CircuitBreakerError,
    CircuitBreakerLayer as TrcbLayer,
    DefaultClassifier,
};

use crate::error::QosError;
use crate::metrics::LimitCounter;

/// Name of the span opened per request by [`CircuitBreakerService`].
const SPAN_NAME: &str = "apollo.qos.circuit_breaker";
/// `name` attribute on the per-request span.
const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";
/// Marks a rejection on the per-request span.
const OPEN_ATTR: &str = "apollo.qos.circuit_breaker.open";

type CircuitFuture<T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

/// Configuration for circuit breaking.
///
/// Controls when the circuit trips open, how long it stays open, and how many consecutive
/// failures trigger an immediate trip regardless of the overall failure rate.
///
/// All fields have sensible defaults, so an empty config is valid.
///
/// # Example
/// ```yaml
/// failure_rate_threshold: 0.5
/// min_requests: 10
/// open_duration: 30s
/// consecutive_failures: 5
/// ```
#[non_exhaustive]
#[configuration]
pub struct CircuitBreakerConfig {
    /// Fraction of requests that must fail before the circuit opens.
    ///
    /// Evaluated only once the window holds at least `min_requests`. Must be in the range
    /// (0.0, 1.0]: a value of `1.0` trips on 100% failure; a value of `0.5` trips on 50%.
    #[config(default = 0.5, validate = validate_failure_rate_threshold)]
    pub(crate) failure_rate_threshold: f64,

    /// Minimum requests in the sliding window before the failure rate is evaluated.
    ///
    /// Prevents the circuit from tripping on a handful of early failures. Must be ≥ 1.
    /// Defaults to `10`.
    #[config(default = NonZeroU32::new(10).unwrap())]
    pub(crate) min_requests: NonZeroU32,

    /// How long the circuit stays open before allowing a single probe request through.
    ///
    /// Must be greater than zero. Defaults to `30s`.
    #[config(
        default = Duration::from(std::time::Duration::from_secs(30)),
        validate = validate_open_duration
    )]
    pub(crate) open_duration: Duration,

    /// Number of consecutive failures that immediately trip the circuit.
    ///
    /// Trips the circuit before a full rate window fills — useful for catching hard failures
    /// fast. Must be ≥ 1. Defaults to `5`.
    #[config(default = NonZeroU32::new(5).unwrap())]
    pub(crate) consecutive_failures: NonZeroU32,
}

fn validate_failure_rate_threshold(value: &f64, mut errors: ErrorCollector) {
    if *value <= 0.0 || *value > 1.0 {
        errors.report_simple("failure_rate_threshold must be greater than 0.0 and at most 1.0");
    }
}

fn validate_open_duration(duration: &Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("open_duration must be greater than zero");
    }
}

/// State for the consecutive-failures trip path.
///
/// Trips the circuit when `threshold` consecutive failures occur without an intervening
/// success. After `open_duration`, the circuit resets to allow a probe request through.
/// A successful probe fully closes the circuit; a failed probe re-opens it.
struct ConsecutiveState {
    count: AtomicU32,
    threshold: u32,
    /// `None` when closed; `Some(instant)` when open since that instant.
    open_since: std::sync::Mutex<Option<Instant>>,
    open_duration: std::time::Duration,
}

impl ConsecutiveState {
    fn new(threshold: u32, open_duration: std::time::Duration) -> Self {
        Self {
            count: AtomicU32::new(0),
            threshold,
            open_since: std::sync::Mutex::new(None),
            open_duration,
        }
    }

    /// Returns `true` if a call should be allowed through.
    ///
    /// If the circuit was open and `open_duration` has elapsed, resets to closed and
    /// returns `true` to allow a probe.
    fn is_permitted(&self) -> bool {
        let mut guard = self.open_since.lock().unwrap();
        match *guard {
            None => true,
            Some(open_since) if open_since.elapsed() >= self.open_duration => {
                *guard = None;
                drop(guard);
                self.count.store(0, Ordering::Release);
                true
            }
            Some(_) => false,
        }
    }

    /// Records a failure. Opens the circuit if the consecutive threshold is reached.
    fn record_failure(&self) {
        let count = self.count.fetch_add(1, Ordering::AcqRel) + 1;
        if count >= self.threshold {
            let mut guard = self.open_since.lock().unwrap();
            if guard.is_none() {
                *guard = Some(Instant::now());
            }
        }
    }

    /// Records a success. Resets the consecutive count and closes the circuit.
    fn record_success(&self) {
        self.count.store(0, Ordering::Release);
        *self.open_since.lock().unwrap() = None;
    }
}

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
    inner_layer: TrcbLayer,
    consecutive_state: Arc<ConsecutiveState>,
    counter: LimitCounter,
}

impl CircuitBreakerLayer {
    /// Create a circuit breaker layer.
    ///
    /// `name` tags metrics and spans — use a name that identifies the downstream service
    /// being protected, such as `"subgraph"` or `"upstream"`.
    ///
    /// All services built from this layer share the same circuit state.
    pub fn new(name: &str, config: CircuitBreakerConfig) -> Self {
        let min = config.min_requests.get() as usize;
        let inner_layer = TrcbLayer::builder()
            .failure_rate_threshold(config.failure_rate_threshold)
            .minimum_number_of_calls(min)
            .sliding_window_size(min)
            .wait_duration_in_open(*config.open_duration)
            .name(name)
            .build();

        Self {
            inner_layer,
            consecutive_state: Arc::new(ConsecutiveState::new(
                config.consecutive_failures.get(),
                *config.open_duration,
            )),
            counter: LimitCounter::new("circuit_breaker", name),
        }
    }
}

impl<S> Layer<S> for CircuitBreakerLayer {
    type Service = CircuitBreakerService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        CircuitBreakerService {
            inner: self.inner_layer.layer(inner),
            consecutive_state: Arc::clone(&self.consecutive_state),
            counter: self.counter.clone(),
        }
    }
}

/// Service that enforces circuit breaking logic around an inner service.
pub struct CircuitBreakerService<S> {
    inner: CircuitBreaker<S, DefaultClassifier>,
    consecutive_state: Arc<ConsecutiveState>,
    counter: LimitCounter,
}

impl<S: Clone> Clone for CircuitBreakerService<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            consecutive_state: Arc::clone(&self.consecutive_state),
            counter: self.counter.clone(),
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
        self.inner.poll_ready(cx).map_err(|e| match e {
            CircuitBreakerError::OpenCircuit => QosError::CircuitOpen.into(),
            CircuitBreakerError::Inner(e) => e.into(),
        })
    }

    fn call(&mut self, req: Req) -> Self::Future {
        // Consecutive-failures check is synchronous. The rate-based check is deferred to the
        // inner future: is_open() returns true in both OPEN and HALF-OPEN states, so checking
        // it here would block the recovery probe. The inner service handles OPEN vs HALF-OPEN
        // correctly, surfacing circuit-open rejections as CircuitBreakerError::OpenCircuit.
        let consecutive_tripped = !self.consecutive_state.is_permitted();

        if consecutive_tripped {
            let guard = self.counter.request_guard();
            guard.reject();
            let response: CircuitFuture<Result<S::Response, BoxError>> =
                Box::pin(std::future::ready(Err(QosError::CircuitOpen.into())));
            return self.counter.instrument(
                response,
                SPAN_NAME,
                ATTR_NAME,
                std::iter::once(KeyValue::new(OPEN_ATTR, true)),
            );
        }

        let guard = self.counter.request_guard();
        let consecutive_state = Arc::clone(&self.consecutive_state);
        let inner_future = self.inner.call(req);

        let response: CircuitFuture<Result<S::Response, BoxError>> = Box::pin(async move {
            match inner_future.await {
                Ok(r) => {
                    consecutive_state.record_success();
                    drop(guard);
                    Ok(r)
                }
                Err(CircuitBreakerError::OpenCircuit) => {
                    opentelemetry::Context::current()
                        .span()
                        .set_attribute(KeyValue::new(OPEN_ATTR, true));
                    guard.reject();
                    Err(QosError::CircuitOpen.into())
                }
                Err(CircuitBreakerError::Inner(e)) => {
                    consecutive_state.record_failure();
                    drop(guard);
                    Err(e.into())
                }
            }
        });

        self.counter
            .instrument(response, SPAN_NAME, ATTR_NAME, std::iter::empty::<KeyValue>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::ParseYamlOptions;
    use apollo_errors::HeapErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
    use apollo_opentelemetry_test::TelemetryContext;
    use http::{Request, Response, StatusCode};
    use std::time::Duration;
    use tower::{ServiceBuilder, ServiceExt as _};

    fn parse(yaml: &str) -> Result<CircuitBreakerConfig, apollo_configuration::ConfigError> {
        apollo_configuration::parse_yaml(yaml, &ParseYamlOptions::default())
    }

    fn make_service(yaml: &str) -> impl tower::Service<
        Request<()>,
        Response = Response<String>,
        Error = BoxError,
        Future = impl std::future::Future<Output = Result<Response<String>, BoxError>>,
    > + Clone {
        let config = parse(yaml).expect("valid config");
        CircuitBreakerLayer::new("server", config).layer(tower::service_fn(
            async |_req: Request<()>| {
                Ok::<_, BoxError>(Response::new("ok".to_string()))
            },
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

    // ── Config parsing ────────────────────────────────────────────────────────

    #[test]
    fn defaults_are_applied_when_config_is_empty() {
        let config = parse("{}").expect("empty config should be valid");
        assert_eq!(config.failure_rate_threshold, 0.5);
        assert_eq!(config.min_requests.get(), 10);
        assert_eq!(*config.open_duration, Duration::from_secs(30));
        assert_eq!(config.consecutive_failures.get(), 5);
    }

    #[test]
    fn valid_full_config_parses() {
        let config = parse(
            r#"
            failure_rate_threshold: 0.8
            min_requests: 20
            open_duration: 1m
            consecutive_failures: 3
        "#,
        )
        .expect("valid config should parse");
        assert_eq!(config.failure_rate_threshold, 0.8);
        assert_eq!(config.min_requests.get(), 20);
        assert_eq!(*config.open_duration, Duration::from_secs(60));
        assert_eq!(config.consecutive_failures.get(), 3);
    }

    #[test]
    fn failure_rate_threshold_at_upper_bound_is_valid() {
        parse("failure_rate_threshold: 1.0").expect("threshold of 1.0 should be valid");
    }

    #[test]
    fn failure_rate_threshold_of_zero_is_rejected() {
        parse("failure_rate_threshold: 0.0").expect_err("threshold of 0.0 should be rejected");
    }

    #[test]
    fn failure_rate_threshold_above_one_is_rejected() {
        parse("failure_rate_threshold: 1.1").expect_err("threshold above 1.0 should be rejected");
    }

    #[test]
    fn min_requests_of_zero_is_rejected() {
        parse("min_requests: 0").expect_err("min_requests of 0 should be rejected");
    }

    #[test]
    fn open_duration_of_zero_is_rejected() {
        parse("open_duration: 0s").expect_err("open_duration of 0s should be rejected");
    }

    #[test]
    fn consecutive_failures_of_zero_is_rejected() {
        parse("consecutive_failures: 0").expect_err("consecutive_failures of 0 should be rejected");
    }

    // ── Layer behaviour ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn accepted_request_passes_through() {
        let service = make_service(r#"
            failure_rate_threshold: 0.5
            min_requests: 10
            consecutive_failures: 10
        "#);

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
        let service = make_failing_service(r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#);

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
        let service = make_failing_service(r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 60s
            consecutive_failures: 10
        "#);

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
        // Use a very short open_duration so the test doesn't have to sleep long.
        let service = make_failing_service(r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 50ms
            consecutive_failures: 2
        "#);

        // Trip the circuit.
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

        // Wait for open_duration to elapse.
        tokio::time::sleep(Duration::from_millis(100)).await;

        // After open_duration, the probe is allowed through. It fails at the inner service (500),
        // not at the circuit breaker (503).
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
        let service = make_failing_service(r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 50ms
            consecutive_failures: 10
        "#);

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

        // Wait for open_duration to elapse.
        tokio::time::sleep(Duration::from_millis(100)).await;

        // After open_duration the probe reaches the inner service (HTTP 500), not the circuit (503).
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
    async fn rate_based_rejection_emits_span_and_metric() {
        let ctx = TelemetryContext::new();

        // consecutive_failures: 10 prevents the consecutive path from firing.
        // min_requests: 2 and failure_rate_threshold: 0.5 trip after 2 failures.
        let service = make_failing_service(r#"
            failure_rate_threshold: 0.5
            min_requests: 2
            open_duration: 60s
            consecutive_failures: 10
        "#);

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
    async fn open_circuit_returns_503_response_via_error_layer() {
        let config = parse(r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#)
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
        let service = make_failing_service(r#"
            failure_rate_threshold: 1.0
            min_requests: 100
            open_duration: 60s
            consecutive_failures: 2
        "#);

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
