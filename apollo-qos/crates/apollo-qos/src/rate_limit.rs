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
use http::Request;
use http::Response;
use std::fmt::Display;
use std::hash::Hash;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;
use tower::BoxError;
use tower::Service;
use tower::ServiceExt as _;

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
type KeyFn<K, ReqBody> = Arc<dyn Fn(&Request<ReqBody>) -> Result<K, BoxError>>;

/// A rate limiting key inside request extensions. Used by the default [`RateLimitLayer`] key
/// function, see [`RateLimitLayer::new`].
///
/// This is a cheaply cloneable wrapper around a string value.
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct RateLimitKey {
    value: Arc<str>,
}

impl<T> From<T> for RateLimitKey
where
    T: Into<Arc<str>>,
{
    fn from(value: T) -> Self {
        Self {
            value: value.into(),
        }
    }
}

impl RateLimitKey {
    /// Return the key value as a string.
    pub fn as_str(&self) -> &str {
        self.value.as_ref()
    }
}

impl AsRef<[u8]> for RateLimitKey {
    fn as_ref(&self) -> &[u8] {
        self.value.as_bytes()
    }
}

impl AsRef<str> for RateLimitKey {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Display for RateLimitKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", &self.value)
    }
}

impl RateLimitKey {
    /// Returns a tower layer that stores a rate limit key on the request extensions, based on a
    /// custom key function.
    ///
    /// # Async
    /// This layer only supports synchronous key functions. If you need to do an asynchronous
    /// lookup, like fetching data about a user, you have two options:
    /// - Do asynchronous work separately in an earlier layer, and store the result in request extensions. You can then retrieve the result in your key function.
    /// - Instead of using a key function, build your own asynchronous layer that stores
    ///   [`RateLimitKey`] in request extensions before calling the inner service.
    ///
    /// Be careful with doing asynchronous work to compute a key: key computation is not rate
    /// limited.
    ///
    /// # Errors
    /// When the key function returns an error, it's returned as an error from the tower service,
    /// not as an error _response_. Such errors can be turned into a response with
    /// [`apollo_errors::tower_http::ErrorLayer`]. It's recommended to use [`apollo_errors::Error`]
    /// for any errors you return.
    ///
    /// # Example
    /// ```rust
    /// use tower::ServiceBuilder;
    /// use apollo_qos::rate_limit::RateLimitConfig;
    /// use apollo_qos::rate_limit::RateLimitKey;
    /// use apollo_qos::rate_limit::RateLimitLayer;
    ///
    /// // Allow 10 requests per second
    /// let config: RateLimitConfig = apollo_configuration::parse_yaml(r#"
    ///     period: 1s
    ///     limit: 10
    /// "#, &Default::default()).expect("valid config");
    ///
    /// let service = tower::service_fn(async |_req: http::Request<()>| {
    ///     Ok::<_, tower::BoxError>(http::Response::new("ok".to_string()))
    /// });
    ///
    /// let service = ServiceBuilder::new()
    ///     // Key by client IP as specified in the X-Forwarded-For header
    ///     .layer(RateLimitKey::provide(|req| {
    ///         client_ip::rightmost_x_forwarded_for(req.headers())
    ///             .map(|ip| ip.to_string())
    ///     }))
    ///     // <- Here, you can insert any other layers that may override the rate limit key, such
    ///     //    as user extensibility layers.
    ///     .layer(RateLimitLayer::new(config))
    ///     .service(service);
    /// ```
    pub fn provide<K, KeyErr, ReqBody, S>(
        key_fn: impl Fn(&Request<ReqBody>) -> Result<K, KeyErr> + 'static,
    ) -> impl tower::Layer<S>
    where
        K: Into<Self>,
        KeyErr: Into<BoxError>,
        S: Service<Request<ReqBody>>,
        S::Error: Into<BoxError>,
    {
        let key_fn: KeyFn<_, _> = Arc::new(move |req| key_fn(req).map_err(Into::into));

        tower::layer::layer_fn(move |inner: S| {
            let key_fn = key_fn.clone();
            inner.filter(move |mut req| {
                let key: RateLimitKey = key_fn(&req)?.into();
                req.extensions_mut().insert(key);
                Ok::<_, BoxError>(req)
            })
        })
    }

    /// Returns a tower layer that stores a rate limit key in request extensions, based on client IP,
    /// behind a reverse proxy, using the `X-Forwarded-For` header.
    ///
    /// This is just one possible way of keying by IP. It is not suitable for all use cases.
    /// Consider implementing your own key function using the [`client_ip`] crate, as shown in
    /// [`RateLimitKey::provide`].
    pub fn by_proxied_ip<ReqBody, S>() -> impl tower::Layer<S>
    where
        S: Service<Request<ReqBody>>,
        S::Error: Into<BoxError>,
    {
        Self::provide(|req| {
            client_ip::rightmost_x_forwarded_for(req.headers()).map(|ip| ip.to_string())
        })
    }
}

/// A layer that temporarily blocks requests with [HTTP 429] once a quota is exceeded.
///
/// # Purpose
/// Rate limit quota applies per "key", which can be anything derived from the request--client IPs,
/// API keys, etc. A large volume of requests under key A does not limit requests under key B. The
/// rate limiting layer rejects abusive request volumes from individual clients, but does not
/// necessarily protect the stability of your application as a whole.
/// For that, use the [ConcurrencyLimitLayer].
///
/// Keys can be provided in two ways:
/// - By storing a [RateLimitKey] in request extensions. This is recommended if you want key
///   computation to be user-extensible, for example using WebAssembly plugins. In this case, use
///   [`RateLimitLayer::new`].
/// - By hardcoding a key function. This is recommended if you do not require user extensibility.
///   In this case, use [`RateLimitLayer::with_key`].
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
pub struct RateLimitLayer<K, C, ReqBody>
where
    K: Eq + Hash + Clone,
    C: governor::clock::Clock,
{
    governor: Governor<K, C>,
    key_fn: KeyFn<K, ReqBody>,
}

impl<K, C, ReqBody> RateLimitLayer<K, C, ReqBody>
where
    K: Eq + Hash + Clone,
    C: governor::clock::Clock,
{
    /// Create a rate limiting layer with a custom clock. Usage is not recommended outside of
    /// tests.
    pub fn with_clock<KeyErr>(
        config: RateLimitConfig,
        clock: C,
        key_fn: impl Fn(&Request<ReqBody>) -> Result<K, KeyErr> + 'static,
    ) -> Self
    where
        KeyErr: Into<BoxError>,
    {
        let quota = Quota::with_period(*config.period)
            .expect("period guaranteed non-zero by config validation")
            .allow_burst(config.limit);
        let state = Default::default();
        let governor = Arc::new(RateLimiter::new(quota, state, clock));
        let key_fn: KeyFn<_, _> = Arc::new(move |req| key_fn(req).map_err(Into::into));

        Self { governor, key_fn }
    }
}

impl<K, ReqBody> RateLimitLayer<K, DefaultClock, ReqBody>
where
    K: Eq + Hash + Clone,
{
    /// Create a rate limiting layer with a custom key function.
    ///
    /// **Important**: The recommended way to provide a rate limiting key is through request
    /// extensions, which is the *default key function* used by [`RateLimitLayer::new`]. You should
    /// only use `with_key` if you do _not_ want this.
    ///
    /// # Errors
    /// When the key function returns an error, it's returned as an error from the tower service,
    /// not as an error _response_. Such errors can be turned into a response with
    /// [`apollo_errors::tower_http::ErrorLayer`]. It's recommended to use [`apollo_errors::Error`]
    /// for any errors you return.
    pub fn with_key<KeyErr>(
        config: RateLimitConfig,
        key_fn: impl Fn(&Request<ReqBody>) -> Result<K, KeyErr> + 'static,
    ) -> Self
    where
        KeyErr: Into<BoxError>,
    {
        Self::with_clock(config, DefaultClock::default(), key_fn)
    }
}

impl<ReqBody> RateLimitLayer<RateLimitKey, DefaultClock, ReqBody> {
    /// Create a rate limiting layer. Rate limiting operates on a key, which is taken from the
    /// request extensions, and which you must populate separately.
    ///
    /// This approach is recommended because it allows user extensibility of the rate limiting key,
    /// for example through WebAssembly plugins.
    ///
    /// If the request does not have a [`RateLimitKey`] in extensions, an internal server error is
    /// returned.
    pub fn new(config: RateLimitConfig) -> Self {
        Self::with_key(config, |req| {
            req.extensions()
                .get::<RateLimitKey>()
                .cloned()
                .ok_or(QosError::RateLimitKeyMissing)
        })
    }
}

impl<K, C, S, ReqBody> tower::Layer<S> for RateLimitLayer<K, C, ReqBody>
where
    K: Eq + Hash + Clone,
    C: governor::clock::Clock,
{
    type Service = RateLimitService<K, C, S, ReqBody>;

    fn layer(&self, inner: S) -> Self::Service {
        RateLimitService {
            governor: self.governor.clone(),
            key_fn: self.key_fn.clone(),
            inner,
        }
    }
}

/// Service that calls the inner service only if allowed by the rate limiter.
///
/// The readiness of the `RateLimitService` is not affected by the state of the rate limit. The
/// service will be considered ready but return an error when called.
#[derive(Clone)]
pub struct RateLimitService<K, C, S, ReqBody>
where
    K: Eq + Hash + Clone,
    C: governor::clock::Clock,
{
    governor: Governor<K, C>,
    key_fn: KeyFn<K, ReqBody>,
    inner: S,
}

impl<K, C, S, ReqBody, RespBody> Service<Request<ReqBody>> for RateLimitService<K, C, S, ReqBody>
where
    K: Eq + Hash + Clone,
    C: governor::clock::Clock,
    S: Service<Request<ReqBody>, Response = Response<RespBody>>,
    S::Error: Into<BoxError>,
{
    type Response = Response<RespBody>;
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

    fn call(&mut self, req: Request<ReqBody>) -> Self::Future {
        let key = match (self.key_fn)(&req) {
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

    use super::RateLimitLayer;
    use apollo_configuration::ParseYamlOptions;
    use apollo_errors::Error;
    use apollo_errors::tower_http::ErrorLayer;
    use governor::clock::FakeRelativeClock;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http::header;
    use http_body_util::BodyExt as _;
    use std::time::Duration;
    use tower::BoxError;
    use tower::Layer as _;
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

        let service = RateLimitLayer::with_key(config, |_req| Ok::<_, tower::BoxError>(()))
            .layer(mock_service);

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
            .layer(RateLimitLayer::with_clock(config, clock.clone(), |_req| {
                Ok::<_, tower::BoxError>(())
            }))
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
            .layer(RateLimitLayer::with_clock(config, clock.clone(), |_req| {
                Ok::<_, tower::BoxError>(())
            }))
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
