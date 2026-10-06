//! Provides a rate limiting tower layer using a token bucket strategy.
//!
//! Token buckets allow short bursts of traffic. Users are less likely to hit limits than with
//! other limiting strategies, though it's not trivial to understand exactly when you'll be
//! limited. This blog post has some helpful visualizations:
//! <https://smudge.ai/blog/ratelimit-algorithms#token-buckets>

use crate::error::QosError;
use crate::error::RATE_LIMITED_CODE;
use crate::metrics::instrument_span;
use crate::rate_limit::config::Mode;
use crate::rate_limit::key::ExtractKey;
use crate::rate_limit::key::KeyFromExtension;
use crate::rate_limit::key::KeyFromFn;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::classes::ClassLabels;
use crate::rate_limit::telemetry::decision::DecisionCounter;
use crate::rate_limit::telemetry::decision::Verdict;
use crate::response::ResponseFuture;
use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_opentelemetry::tower::TracedFuture;
use governor::Quota;
use governor::RateLimiter;
use governor::clock::DefaultClock;
use governor::clock::Reference;
use governor::middleware::StateInformationMiddleware;
use opentelemetry::KeyValue;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tower::BoxError;
use tower::Service;

pub mod config;
pub(crate) mod gcra;
pub mod key;
pub mod layer;
pub mod store;
mod telemetry;

pub use gcra::Decision;
pub use gcra::QuotaSnapshot;

/// Name of the span opened per request by [`RateLimitService`].
const SPAN_NAME: &str = "apollo.qos.rate_limit";
/// `name` attribute on the per-request span.
const ATTR_NAME: &str = "apollo.qos.rate_limit.name";
/// Marks a rejection on the per-request span.
const EXCEEDED_ATTR: &str = "apollo.qos.rate_limit.exceeded";

/// Configuration for rate limiting requests.
///
/// Rate limiting uses a token buckets strategy. Users have a quota of requests indicated by the
/// `limit` option. Each `period`, the quota is refilled by one request. For example, given a
/// period of 1s and a limit of 60, users are effectively allowed 60 requests per minute.
#[configuration]
pub struct RateLimitConfig {
    /// Bucket refill period. A request will be added to the quota at this interval, until the
    /// bucket is full.
    #[config(required, validate = duration_non_zero)]
    pub period: apollo_configuration::types::Duration,

    /// Requests allowed per bucket.
    #[config(required)]
    pub limit: NonZeroU32,
}

fn duration_non_zero(duration: &apollo_configuration::types::Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("Rate limit period must be non-zero");
    }
}

type Governor<K, C> = Arc<
    RateLimiter<
        K,
        governor::state::keyed::DefaultKeyedStateStore<K>,
        C,
        StateInformationMiddleware,
    >,
>;

pub use key::RateLimitKey;

/// A layer that temporarily blocks requests with [HTTP 429] once a quota is exceeded.
///
/// # Observability
///
/// Every request opens an `apollo.qos.rate_limit` span carrying
/// `apollo.qos.rate_limit.name = <name>`. On rejection the span additionally records
/// `apollo.qos.rate_limit.exceeded = true`. Non-exempt requests increment the
/// `apollo.qos.rate_limit.requests` counter as a local check:
/// `apollo.qos.rate_limit.policy_class` and `apollo.qos.rate_limit.rate_class` are `"other"`,
/// `apollo.qos.rate_limit.scope` and `apollo.qos.rate_limit.decided_by` are `"local"`, and
/// `apollo.qos.rate_limit.status` and `apollo.qos.rate_limit.reason` are `"accepted"` and
/// `"admitted"` or `"rejected"` and `"quota_exhausted"`. Rejections also carry
/// `error.type = "quota_exhausted"` and `apollo.qos.rate_limit.error.code = "qos::rate_limited"`.
///
/// # Purpose
/// Rate limit quota applies per "key", which can be anything derived from the request--client IPs,
/// API keys, etc. A large volume of requests under key A does not limit requests under key B. The
/// rate limiting layer rejects abusive request volumes from individual clients, but does not
/// necessarily protect the stability of your application as a whole.
/// For that, use the [ConcurrencyLimitLayer].
///
/// # Keying
/// Keys can be provided in two ways:
/// - By storing a [RateLimitKey] in request extensions. This is recommended if you want key
///   computation to be user-extensible, for example using WebAssembly plugins. In this case, use
///   [`RateLimitLayer::new`].
/// - By hardcoding a key function. This is recommended if you do not require user extensibility.
///   In this case, use [`RateLimitLayer::with_key`].
///
/// You can add a key to extensions in a custom layer, or using [`RateLimitKey::provide`].
///
/// # Exemptions
/// Key functions can return `Option<K>` instead of `Result<K, E>`. Returning `None` exempts the
/// request from rate limiting entirely — it is passed through without consuming any quota. This is
/// useful when certain requests (e.g. authenticated or internal traffic) should bypass limits.
///
/// # Layer placement
/// Rate limiting is security-critical and should be placed towards the front of your layer stack.
///
/// The `RateLimitLayer` returns an error when the rate limit is reached. It must be placed
/// **after** the apollo-errors [ErrorLayer].
///
/// If you have web browser clients, the rate limiting layer and the [ErrorLayer] should be placed
/// **after** the [CorsLayer]. `RateLimitLayer` can short-circuit with a response, and browser
/// clients would not be able to understand the response if [CorsLayer] is not applied in front.
///
/// # Example
/// ```rust
/// use apollo_errors::tower_http::ErrorLayer;
/// use apollo_qos::rate_limit::RateLimitConfig;
/// use apollo_qos::rate_limit::RateLimitLayer;
/// use http::Request;
/// use http::Response;
/// use tower::ServiceBuilder;
/// use std::num::NonZeroUsize;
///
/// // Allow 50 requests per second
/// let parser = apollo_configuration::ConfigParser::<RateLimitConfig>::builder().build().unwrap();
/// let config = parser.parse_yaml(r#"
///     period: 1s
///     limit: 50
/// "#).unwrap();
/// let service = tower::service_fn(async |_req: &Request<()>| {
///     // Simulate some work
///     tokio::time::sleep(std::time::Duration::from_millis(25)).await;
///     Ok::<_, tower::BoxError>(Response::new("success".to_string()))
/// });
///
/// let service = ServiceBuilder::new()
///     // Return errors as HTML, JSON, etc responses depending on `Accept` header
///     .layer(ErrorLayer::new())
///     .layer(RateLimitLayer::with_key("server", config, |req: &Request<()>| {
///         // Key by client IP as specified in the X-Forwarded-For header
///         client_ip::rightmost_x_forwarded_for(req.headers())
///             .map(|ip| ip.to_string())
///     }))
///     .service(service);
/// ```
///
/// [HTTP 429]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/429
/// [ConcurrencyLimitLayer]: crate::concurrency_limit::ConcurrencyLimitLayer
/// [CorsLayer]: apollo_cors::CorsLayer
/// [ErrorLayer]: apollo_errors::tower_http::ErrorLayer
#[derive(Clone)]
pub struct RateLimitLayer<C, K>
where
    C: governor::clock::Clock,
{
    governor: Governor<RateLimitKey, C>,
    extractor: K,
    name: Arc<str>,
    counter: DecisionCounter,
}

impl<C, K> RateLimitLayer<C, K>
where
    C: governor::clock::Clock,
{
    /// Create a rate limiting layer with a custom clock, pub(crate) for tests.
    pub(crate) fn with_clock(name: &str, config: RateLimitConfig, clock: C, extractor: K) -> Self {
        let quota = Quota::with_period(*config.period)
            .expect("period guaranteed non-zero by config validation")
            .allow_burst(config.limit);
        let state = Default::default();
        let governor = Arc::new(RateLimiter::new(quota, state, clock));

        Self {
            governor,
            extractor,
            name: Arc::from(name),
            counter: DecisionCounter::new(Mode::Enforce),
        }
    }
}

impl<F> RateLimitLayer<DefaultClock, KeyFromFn<F>> {
    /// Create a rate limiting layer with a custom key function.
    ///
    /// **Important**: The recommended way to provide a rate limiting key is through request
    /// extensions, which is the *default key function* used by [`RateLimitLayer::new`]. You should
    /// only use `with_key` if you do _not_ want this.
    ///
    /// The `name` parameter is used to tag rate limiting metrics. For rate limiting incoming
    /// requests from the network, the recommended name is "server". Other limit names are up
    /// to developer discretion.
    ///
    /// The key function can return `Result<K, E>` (fallible) or `Option<K>` (where `None` exempts
    /// the request from rate limiting).
    ///
    /// # Errors
    /// When the key function returns an error, it's returned as an error from the tower service,
    /// not as an error _response_. Such errors can be turned into a response with
    /// [`apollo_errors::tower_http::ErrorLayer`]. It's recommended to use [`apollo_errors::Error`]
    /// for any errors you return.
    pub fn with_key(name: &str, config: RateLimitConfig, key_fn: F) -> Self {
        Self::with_clock(name, config, DefaultClock::default(), KeyFromFn(key_fn))
    }
}

impl RateLimitLayer<DefaultClock, KeyFromExtension> {
    /// Create a rate limiting layer. Rate limiting operates on a key, which is taken from the
    /// request extensions, and which you must populate separately. See the [RateLimitLayer]
    /// documentation.
    ///
    /// If the request does not have a [`RateLimitKey`] in extensions, an internal server error is
    /// returned.
    ///
    /// The `name` parameter is used to tag rate limiting metrics. For rate limiting incoming
    /// requests from the network, the recommended name is "server". Other limit names are up
    /// to developer discretion.
    pub fn new(name: &str, config: RateLimitConfig) -> Self {
        Self::with_clock(name, config, DefaultClock::default(), KeyFromExtension)
    }
}

impl<C, K, S> tower::Layer<S> for RateLimitLayer<C, K>
where
    C: governor::clock::Clock,
    K: Clone,
{
    type Service = RateLimitService<C, K, S>;

    fn layer(&self, inner: S) -> Self::Service {
        RateLimitService {
            governor: self.governor.clone(),
            extractor: self.extractor.clone(),
            name: self.name.clone(),
            counter: self.counter.clone(),
            inner,
        }
    }
}

/// Service that calls the inner service only if allowed by the rate limiter.
///
/// The readiness of the `RateLimitService` is not affected by the state of the rate limit. The
/// service will be considered ready but return an error when called.
#[derive(Clone)]
pub struct RateLimitService<C, K, S>
where
    C: governor::clock::Clock,
{
    governor: Governor<RateLimitKey, C>,
    extractor: K,
    name: Arc<str>,
    counter: DecisionCounter,
    inner: S,
}

impl<C, K, S, Req> Service<Req> for RateLimitService<C, K, S>
where
    C: governor::clock::Clock,
    K: ExtractKey<Req>,
    S: Service<Req>,
    S::Error: Into<BoxError>,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = TracedFuture<ResponseFuture<S::Future>>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        // For per-user rate limits, we can't check the limit here, we need to know about the
        // request (eg. to extract client IP). So, we only check that the inner service is ready.
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let mut rejected = false;
        let response = match self.extractor.extract(&req) {
            // Exempt requests bypass the governor check and don't increment the counter.
            // The layer's span still opens below — every request gets one.
            Ok(RateLimitKey::Exempt) => ResponseFuture::inner(self.inner.call(req)),
            Ok(key) => match self.governor.check_key(&key) {
                Ok(_) => {
                    self.counter
                        .record(&ClassLabels::other(), DecidedBy::Local, Verdict::Admitted);
                    ResponseFuture::inner(self.inner.call(req))
                }
                Err(not_until) => {
                    let exhausted = Verdict::Exhausted {
                        kind: RejectionKind::CallerAllowance,
                        code: RATE_LIMITED_CODE,
                    };
                    self.counter
                        .record(&ClassLabels::other(), DecidedBy::Local, exhausted);
                    rejected = true;

                    // With the default governor RateLimitingMiddleware, we only get a
                    // timestamp for when we can receive a request again. This is the most
                    // important for clients, but we could consider writing our own middleware
                    // in future to eg. send in a header how many requests are still left in
                    // your bucket.
                    let now = self.governor.clock().now();
                    let instant = not_until.earliest_possible();
                    let retry_after = Duration::from(instant.duration_since(now));

                    let error = QosError::RateLimited {
                        retry_after: retry_after.as_secs(),
                    };

                    ResponseFuture::error(error.into())
                }
            },
            // If key extraction fails, we do not check the rate limit, so we return early without
            // recording the metric for it.
            Err(err) => ResponseFuture::error(err),
        };

        let exceeded = rejected.then(|| KeyValue::new(EXCEEDED_ATTR, true));
        instrument_span(&self.name, response, SPAN_NAME, ATTR_NAME, exceeded)
    }
}

#[cfg(test)]
mod tests {
    use crate::error::QosError;
    use crate::rate_limit::RateLimitKey;
    use crate::rate_limit::key::KeyFromExtension;

    use super::RateLimitLayer;
    use apollo_errors::Error;
    use apollo_errors::tower_http::ErrorLayer;
    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metrics_snapshot;
    use governor::clock::FakeRelativeClock;
    use http::HeaderName;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http::header;
    use http_body_util::BodyExt as _;
    use std::time::Duration;
    use tower::BoxError;
    use tower::ServiceBuilder;
    use tower::ServiceExt as _;
    use tower_test::mock;

    fn ok_response() -> Response<String> {
        Response::builder()
            .status(StatusCode::OK)
            // Owned `String` implements Body
            .body("ok".to_string())
            .unwrap()
    }

    /// Asserts a response from a service call is a rate-limited `QosError`.
    fn expect_rate_limit_err<B>(result: Result<Response<B>, BoxError>) {
        let Err(err) = result else {
            panic!("should return an error when rate limited");
        };
        let Ok(err) = err.downcast::<QosError>() else {
            panic!("should return a rate limit error");
        };
        assert_eq!(
            err.http_status(),
            StatusCode::TOO_MANY_REQUESTS,
            "should have 429 status code"
        );
    }

    #[tokio::test]
    async fn test_missing_key() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair::<_, Response<()>>();

        let handle_task = tokio::spawn(async move {
            // We need to await the request, so that the mock service can be readied,
            // but we do not expect to actually receive one
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 10
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        let req = Request::get("/").body(()).unwrap();
        let result = service.oneshot(req).await;
        let Err(err) = result else {
            panic!("should return an error when key is missing");
        };
        let Ok(err) = err.downcast::<QosError>() else {
            panic!("should return a key error");
        };
        assert_eq!(
            err.http_status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "should have 500 status code"
        );

        handle_task.await.unwrap();

        // If the key function errors, we do not record a metric, as we didn't actually check the
        // rate limit
        assert_metrics_snapshot!(ctx, @r"[]");
    }

    #[tokio::test]
    async fn test_burst_rate_limited() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        // 10 requests should reach the inner service,
        // the 11th request should be rejected.
        let expected_calls = 10;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 10
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        for _ in 0..10 {
            let req = Request::get("/").body(()).unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        let req = Request::get("/").body(()).unwrap();
        expect_rate_limit_err(service.clone().oneshot(req).await);

        drop(service);

        handle_task.await.unwrap();

        assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit.requests
          description: Number of enforced rate-limit checks and failures to resolve enforced limits
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.error.code: "qos::rate_limited"
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: quota_exhausted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: rejected
                  error.type: quota_exhausted
                value: 1
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: admitted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: accepted
                value: 10
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn test_burst_by_independent_keys() {
        let (mock_service, mut handle) = mock::pair::<Request<()>, _>();

        // 5 requests from each of our two clients should reach the inner service,
        // any additional requests should be rejected
        let expected_calls = 10;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 5
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|req| {
                client_ip::rightmost_x_forwarded_for(req.headers()).map(|ip| ip.to_string())
            }))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");

        let req_a = Request::get("/")
            .header(X_FORWARDED_FOR, "1.0.0.1")
            .body(())
            .unwrap();
        let req_b = Request::get("/")
            .header(X_FORWARDED_FOR, "1.0.0.2")
            .body(())
            .unwrap();

        let requests: Vec<_> = [vec![req_a; 5], vec![req_b; 5]].concat();

        // Maxing out the rate limit for both clients independently should not return an error yet
        for req in &requests {
            let res = service
                .clone()
                .oneshot(req.clone())
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        for req in requests {
            expect_rate_limit_err(service.clone().oneshot(req).await);
        }

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_custom_key_function() {
        let (mock_service, mut handle) = mock::pair();

        // 3 requests to /a should reach the inner service,
        // the 4th request to /a should be rejected,
        // plus 1 request to /b makes 4
        let expected_calls = 4;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 3
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitLayer::with_key(
                "server",
                config,
                |req: &Request<()>| Ok::<_, BoxError>(req.uri().to_string()),
            ))
            .service(mock_service);

        for _ in 0..3 {
            let req = Request::get("/a").body(()).unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        // Different key should not be affected
        let req = Request::get("/b").body(()).unwrap();
        let res = service
            .clone()
            .oneshot(req)
            .await
            .expect("should return a response");
        assert_eq!(res.status(), StatusCode::OK);

        let req = Request::get("/a").body(()).unwrap();
        expect_rate_limit_err(service.clone().oneshot(req).await);

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_rate_limit_bucket_refills() {
        let (mock_service, mut handle) = mock::pair();

        // 5 requests should reach the inner service,
        // then one request is denied,
        // then 2 requests should reach the inner service
        let expected_calls = 7;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1s
            limit: 5
        "#,
            )
            .expect("valid config");

        let clock = FakeRelativeClock::default();
        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::with_clock(
                "server",
                config,
                clock.clone(),
                KeyFromExtension,
            ))
            .service(mock_service);

        let req = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        for _ in 0..5 {
            let res = service
                .clone()
                .oneshot(req.clone())
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        expect_rate_limit_err(service.clone().oneshot(req.clone()).await);

        // Waiting 2 seconds should refill by 2 tokens
        clock.advance(Duration::from_secs(2));

        for _ in 0..2 {
            let res = service
                .clone()
                .oneshot(req.clone())
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        // ...And then we should run out again
        expect_rate_limit_err(service.clone().oneshot(req.clone()).await);

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_rate_limit_response_shape() {
        let (mock_service, mut handle) = mock::pair();

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 24 hours
            limit: 1
        "#,
            )
            .expect("valid config");

        let clock = FakeRelativeClock::default();
        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::with_clock(
                "server",
                config,
                clock.clone(),
                KeyFromExtension,
            ))
            .service(mock_service);

        let json_request = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        let text_request = Request::get("/")
            .header(http::header::ACCEPT, "text/plain")
            .body(())
            .unwrap();

        // Consume our entire limit.
        let res = service
            .clone()
            .oneshot(json_request.clone())
            .await
            .expect("should return a response");
        assert_eq!(res.status(), StatusCode::OK);

        // With ErrorLayer, we should get a formatted response
        let res = service
            .clone()
            .oneshot(json_request.clone())
            .await
            .expect("should return a response");
        assert_eq!(
            res.status(),
            StatusCode::TOO_MANY_REQUESTS,
            "should be rate limited"
        );
        assert!(
            res.headers().contains_key(header::RETRY_AFTER),
            "must have Retry-After header"
        );
        let bytes = res
            .into_body()
            .collect()
            .await
            .expect("should receive full body")
            .to_bytes();

        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("body should be json");
        assert_eq!(
            json,
            serde_json::json!({
              "error": "qos::rate_limited",
              "message": "Your request was rate limited"
            })
        );

        // ...in any format
        let res = service
            .clone()
            .oneshot(text_request.clone())
            .await
            .expect("should return a response");
        assert_eq!(
            res.status(),
            StatusCode::TOO_MANY_REQUESTS,
            "should be rate limited"
        );
        assert!(
            res.headers().contains_key(header::RETRY_AFTER),
            "must have Retry-After header"
        );
        let bytes = res
            .into_body()
            .collect()
            .await
            .expect("should receive full body")
            .to_bytes();

        let text = std::str::from_utf8(&bytes).expect("body should be utf-8");
        assert_eq!(text, "[qos::rate_limited] Your request was rate limited");

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn layers_with_different_names_share_the_request_counter() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request
            assert!(handle.next_request().await.is_none());
        });

        // We'll prepare two separate rate limits, one stricter than the other. Limit names are
        // span attributes only, so the counter aggregates both layers' checks.

        let server_config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 2
        "#,
            )
            .expect("valid config");

        let client_config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 1
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::new("server", server_config))
            .layer(RateLimitLayer::new("client", client_config))
            .service(mock_service);

        for _ in 0..1 {
            let req = Request::get("/").body(()).unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        // Hits the `client` rate limit
        let req = Request::get("/").body(()).unwrap();
        expect_rate_limit_err(service.clone().oneshot(req).await);

        // Hits the `server` rate limit
        let req = Request::get("/").body(()).unwrap();
        expect_rate_limit_err(service.clone().oneshot(req).await);

        drop(service);

        handle_task.await.unwrap();

        // Also do a snapshot check to make sure all the counts are correct
        assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit.requests
          description: Number of enforced rate-limit checks and failures to resolve enforced limits
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.error.code: "qos::rate_limited"
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: quota_exhausted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: rejected
                  error.type: quota_exhausted
                value: 2
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: admitted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: accepted
                value: 3
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn accepted_request_emits_rate_limit_span() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 10
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        let res = service
            .oneshot(Request::get("/").body(()).unwrap())
            .await
            .expect("under-limit request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        handle_task.await.unwrap();

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.rate_limit.name: server
        "#);
        assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit.requests
          description: Number of enforced rate-limit checks and failures to resolve enforced limits
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: admitted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: accepted
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn rejected_request_emits_rate_limit_span() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1h
            limit: 1
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        // Consume the one available token.
        let res = service
            .clone()
            .oneshot(Request::get("/").body(()).unwrap())
            .await
            .expect("first request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        // Second request is rate-limited.
        expect_rate_limit_err(service.oneshot(Request::get("/").body(()).unwrap()).await);

        handle_task.await.unwrap();

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.rate_limit.name: server
        - name: apollo.qos.rate_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.rate_limit.exceeded: "true"
            apollo.qos.rate_limit.name: server
        "#);
        assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit.requests
          description: Number of enforced rate-limit checks and failures to resolve enforced limits
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.error.code: "qos::rate_limited"
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: quota_exhausted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: rejected
                  error.type: quota_exhausted
                value: 1
              - attributes:
                  apollo.qos.rate_limit.decided_by: local
                  apollo.qos.rate_limit.policy_class: other
                  apollo.qos.rate_limit.rate_class: other
                  apollo.qos.rate_limit.reason: admitted
                  apollo.qos.rate_limit.scope: local
                  apollo.qos.rate_limit.status: accepted
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn exempt_request_emits_rate_limit_span_without_counter() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 1
        "#,
            )
            .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req: &Request<()>| {
                RateLimitKey::Exempt
            }))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        let res = service
            .oneshot(Request::get("/").body(()).unwrap())
            .await
            .expect("exempt request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        handle_task.await.unwrap();

        // Exempt requests still open the layer's span (with the name attribute, no exceeded).
        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.rate_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.rate_limit.name: server
        "#);
        // ...but do not increment the counter — exempt requests bypass rate limiting entirely.
        assert_metrics_snapshot!(ctx, @r"[]");
    }

    #[tokio::test]
    async fn test_exempt_key_bypasses_rate_limit() {
        let ctx = TelemetryContext::new();
        let (mock_service, mut handle) = mock::pair();

        // All 20 requests should reach the inner service because they're exempt.
        let expected_calls = 20;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 1
        "#,
            )
            .expect("valid config");

        // Provide an Exempt key for every request.
        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req: &Request<()>| {
                RateLimitKey::Exempt
            }))
            .layer(RateLimitLayer::new("server", config))
            .service(mock_service);

        // With a limit of 1, normally only the first request would succeed.
        // Because all requests are exempt, all 20 should pass.
        for _ in 0..20 {
            let req = Request::get("/").body(()).unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("exempt request should not be rate limited");
            assert_eq!(res.status(), StatusCode::OK);
        }

        drop(service);

        handle_task.await.unwrap();

        // Exempt requests should not record any metrics.
        assert_metrics_snapshot!(ctx, @r"[]");
    }

    #[tokio::test]
    async fn test_exempt_mixed_with_keyed_requests() {
        let (mock_service, mut handle) = mock::pair::<Request<()>, _>();

        // 2 keyed requests pass + 10 exempt requests pass = 12 total
        let expected_calls = 12;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                send_response.send_response(ok_response());
            }

            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(
                r#"
            period: 1min
            limit: 2
        "#,
            )
            .expect("valid config");

        // Requests with X-Exempt header bypass rate limiting; others are keyed by IP.
        let service = ServiceBuilder::new()
            .layer(RateLimitLayer::with_key(
                "server",
                config,
                |req: &Request<()>| {
                    if req.headers().contains_key("x-exempt") {
                        None
                    } else {
                        Some(String::from("client-a"))
                    }
                },
            ))
            .service(mock_service);

        // Use up the rate limit quota with keyed requests.
        for _ in 0..2 {
            let req = Request::get("/").body(()).unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("should return a response");
            assert_eq!(res.status(), StatusCode::OK);
        }

        // Next keyed request should be rate limited.
        let req = Request::get("/").body(()).unwrap();
        expect_rate_limit_err(service.clone().oneshot(req).await);

        // Exempt requests should still pass through despite the exhausted quota.
        for _ in 0..10 {
            let req = Request::get("/")
                .header("x-exempt", "true")
                .body(())
                .unwrap();
            let res = service
                .clone()
                .oneshot(req)
                .await
                .expect("exempt request should bypass rate limit");
            assert_eq!(res.status(), StatusCode::OK);
        }

        drop(service);

        handle_task.await.unwrap();
    }
}
