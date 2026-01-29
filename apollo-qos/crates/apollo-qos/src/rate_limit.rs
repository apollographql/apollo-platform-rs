//! Provides a rate limiting tower layer using a token bucket strategy.
//!
//! Token buckets allow short bursts of traffic. Users are less likely to hit limits than with
//! other limiting strategies, though it's not trivial to understand exactly when you'll be
//! limited. This blog post has some helpful visualizations:
//! <https://smudge.ai/blog/ratelimit-algorithms#token-buckets>

use crate::error::QosError;
use crate::response::ResponseFuture;
use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use governor::Quota;
use governor::RateLimiter;
use governor::clock::DefaultClock;
use governor::clock::Reference;
use governor::middleware::StateInformationMiddleware;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tower::BoxError;
use tower::Service;

mod key;
pub mod strategy;

pub use strategy::KeyStrategy;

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
/// # Purpose
/// Rate limit quota applies per "key", which can be anything derived from the request--client IPs,
/// API keys, etc. A large volume of requests under key A does not limit requests under key B. The
/// rate limiting layer rejects abusive request volumes from individual clients, but does not
/// necessarily protect the stability of your application as a whole.
/// For that, use the [ConcurrencyLimitLayer].
///
/// # Key Strategies
/// The rate limit layer requires a [`KeyStrategy`] to extract keys from requests. Built-in
/// strategies include:
///
/// - [`strategy::ByForwardedIp`] - Key by client IP from the `X-Forwarded-For` header
/// - [`strategy::FromExtensions`] - Read the key from request extensions (for user extensibility)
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
/// [HTTP 429]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/429
/// [ConcurrencyLimitLayer]: crate::concurrency_limit::ConcurrencyLimitLayer
/// [CorsLayer]: apollo_cors::CorsLayer
/// [ErrorLayer]: apollo_errors::tower_http::ErrorLayer
pub struct RateLimitLayer<K, C = DefaultClock>
where
    C: governor::clock::Clock,
{
    governor: Governor<RateLimitKey, C>,
    key_strategy: K,
}

impl<K, C> RateLimitLayer<K, C>
where
    K: Clone,
    C: governor::clock::Clock,
{
    /// Create a rate limiting layer with a custom clock. Usage is not recommended outside of
    /// tests.
    pub fn with_clock(config: RateLimitConfig, key_strategy: K, clock: C) -> Self {
        let quota = Quota::with_period(*config.period)
            .expect("period guaranteed non-zero by config validation")
            .allow_burst(config.limit);
        let state = Default::default();
        let governor = Arc::new(RateLimiter::new(quota, state, clock));

        Self {
            governor,
            key_strategy,
        }
    }
}

impl<K: Clone> RateLimitLayer<K, DefaultClock> {
    /// Create a rate limiting layer with the given key strategy.
    ///
    /// See [`strategy`] for available strategies, or implement [`KeyStrategy`] for custom logic.
    pub fn new(config: RateLimitConfig, key_strategy: K) -> Self {
        Self::with_clock(config, key_strategy, DefaultClock::default())
    }
}

impl RateLimitLayer<strategy::KeyFn<()>, DefaultClock> {
    /// Create a rate limiting layer with a custom key extraction function.
    ///
    /// This is a convenience method that wraps the closure in a [`strategy::KeyFn`].
    ///
    /// # Example
    /// ```rust
    /// use tower::ServiceBuilder;
    /// use apollo_qos::rate_limit::{RateLimitConfig, RateLimitLayer};
    ///
    /// let config: RateLimitConfig = apollo_configuration::parse_yaml(r#"
    ///     period: 1s
    ///     limit: 10
    /// "#, &Default::default()).expect("valid config");
    ///
    /// let service = tower::service_fn(async |_req: http::Request<()>| {
    ///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
    /// });
    ///
    /// // Key by a custom header
    /// let service = ServiceBuilder::new()
    ///     .layer(RateLimitLayer::with_fn(config, |req: &http::Request<()>| {
    ///         req.headers()
    ///             .get("X-Api-Key")
    ///             .and_then(|v| v.to_str().ok())
    ///             .map(|s| s.to_string())
    ///             .ok_or_else(|| tower::BoxError::from("Missing API key"))
    ///     }))
    ///     .service(service);
    /// ```
    pub fn with_fn<F, Req, K, E>(
        config: RateLimitConfig,
        key_fn: F,
    ) -> RateLimitLayer<strategy::KeyFn<F>, DefaultClock>
    where
        F: Fn(&Req) -> Result<K, E> + Send + Sync + 'static,
        K: Into<RateLimitKey>,
        E: Into<BoxError>,
    {
        RateLimitLayer::new(config, strategy::KeyFn::new(key_fn))
    }
}

impl<K, C, S> tower::Layer<S> for RateLimitLayer<K, C>
where
    K: Clone,
    C: governor::clock::Clock,
{
    type Service = RateLimitService<K, C, S>;

    fn layer(&self, inner: S) -> Self::Service {
        RateLimitService {
            governor: self.governor.clone(),
            key_strategy: self.key_strategy.clone(),
            inner,
        }
    }
}

/// Service that calls the inner service only if allowed by the rate limiter.
///
/// The readiness of the `RateLimitService` is not affected by the state of the rate limit. The
/// service will be considered ready but return an error when called.
#[derive(Clone)]
pub struct RateLimitService<K, C, S>
where
    C: governor::clock::Clock,
{
    governor: Governor<RateLimitKey, C>,
    key_strategy: K,
    inner: S,
}

impl<K, C, S, Req, Resp> Service<Req> for RateLimitService<K, C, S>
where
    K: KeyStrategy<Req>,
    C: governor::clock::Clock,
    S: Service<Req, Response = Resp>,
    S::Error: Into<BoxError>,
{
    type Response = Resp;
    type Error = BoxError;
    type Future = ResponseFuture<S::Future>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        // For per-user rate limits, we can't check the limit here, we need to know about the
        // request (eg. to extract client IP). So, we only check that the inner service is ready.
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let key = match self.key_strategy.extract(&req) {
            Ok(key) => key,
            Err(err) => return ResponseFuture::error(err),
        };

        match self.governor.check_key(&key) {
            Ok(_) => ResponseFuture::inner(self.inner.call(req)),
            Err(not_until) => {
                // With the default governor RateLimitingMiddleware, we only get a timestamp for
                // when we can receive a request again. This is the most important for clients, but
                // we could consider writing our own middleware in future to eg. send in a header
                // how many requests are still left in your bucket.
                let now = self.governor.clock().now();
                let instant = not_until.earliest_possible();
                let retry_after = Duration::from(instant.duration_since(now));

                let error = QosError::RateLimited {
                    retry_after: retry_after.as_secs(),
                };

                ResponseFuture::error(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::error::QosError;
    use crate::rate_limit::RateLimitKey;
    use crate::rate_limit::strategy::{ByForwardedIp, FromExtensions};

    use super::RateLimitLayer;
    use apollo_configuration::ParseYamlOptions;
    use apollo_errors::ErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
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
        let (mock_service, mut handle) = mock::pair::<_, Response<()>>();

        let handle_task = tokio::spawn(async move {
            // We need to await the request, so that the mock service can be readied,
            // but we do not expect to actually receive one
            assert!(handle.next_request().await.is_none());
        });

        let config = apollo_configuration::parse_yaml(
            r#"
            period: 1min
            limit: 10
        "#,
            &ParseYamlOptions::default(),
        )
        .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitLayer::new(config, FromExtensions))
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
    }

    #[tokio::test]
    async fn test_burst_rate_limited() {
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

        let config = apollo_configuration::parse_yaml(
            r#"
            period: 1min
            limit: 10
        "#,
            &ParseYamlOptions::default(),
        )
        .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::new(config, FromExtensions))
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

        let config = apollo_configuration::parse_yaml(
            r#"
            period: 1min
            limit: 5
        "#,
            &ParseYamlOptions::default(),
        )
        .expect("valid config");

        let service = ServiceBuilder::new()
            .layer(RateLimitLayer::new(config, ByForwardedIp))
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

        let config = apollo_configuration::parse_yaml(
            r#"
            period: 1s
            limit: 5
        "#,
            &ParseYamlOptions::default(),
        )
        .expect("valid config");

        let clock = FakeRelativeClock::default();
        let service = ServiceBuilder::new()
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::with_clock(
                config,
                FromExtensions,
                clock.clone(),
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

        let config = apollo_configuration::parse_yaml(
            r#"
            period: 24 hours
            limit: 1
        "#,
            &ParseYamlOptions::default(),
        )
        .expect("valid config");

        let clock = FakeRelativeClock::default();
        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(RateLimitKey::provide(|_req| Ok::<_, tower::BoxError>("")))
            .layer(RateLimitLayer::with_clock(
                config,
                FromExtensions,
                clock.clone(),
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
}
