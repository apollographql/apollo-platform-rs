//! Provides a rate limiting tower layer using a token bucket strategy.
//!
//! Token buckets allow short bursts of traffic. Users are less likely to hit limits than with
//! other limiting strategies, though it's not trivial to understand exactly when you'll be
//! limited. This blog post has some helpful visualizations:
//! <https://smudge.ai/blog/ratelimit-algorithms#token-buckets>

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_errors::Error;
use apollo_errors::HeapErrorExt;
use apollo_errors::miette;
use bytes::Bytes;
use governor::DefaultKeyedRateLimiter;
use governor::NotUntil;
use governor::Quota;
use governor::clock::Clock as _;
use governor::clock::QuantaClock;
use governor::clock::QuantaInstant;
use governor::clock::Reference;
use governor::middleware::StateInformationMiddleware;
use http::HeaderValue;
use http::Request;
use http::Response;
use http::StatusCode;
use http_body::Body;
use http_body_util::Either;
use http_body_util::Full;
use std::hash::Hash;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::task::Poll;
use std::task::ready;
use std::time::Duration;
use tower::BoxError;
use tower::Service;

// We'll have to manually build an error response in the rate limit layer,
// because we need to specify headers (unsupported by ErrorLayer). The
// response format will be hardcoded for now `.to_json()` but can be negotiated
// in the future when apollo-errors adds support.
#[derive(Debug, Error, miette::Diagnostic)]
enum RateLimitError {
    #[error("Your request was rate limited")]
    #[diagnostic(code(qos::rate_limited))]
    RateLimited,
}

/// Configuration for rate limiting requests.
///
/// Rate limiting uses a token buckets strategy. Users have a quota of requests indicated by the
/// `limit` option. Each `period`, the quota is refilled by one request. For example, given a
/// period of 1s and a limit of 60, users are effectively allowed 60 requests per minute.
#[configuration]
pub struct RateLimitConfig {
    /// Bucket refill period. A request will be added to the quota at this interval, until the
    /// bucket is full.
    #[config(validate = duration_non_zero)]
    pub period: Duration,

    /// Requests allowed per bucket.
    #[config(required)]
    pub limit: NonZeroU32,
}

fn duration_non_zero(duration: &std::time::Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("Rate limit period must be non-zero");
    }
}

type Governor<K> = Arc<DefaultKeyedRateLimiter<K, StateInformationMiddleware>>;

/// A layer that temporarily blocks requests once a (per-client or global) quota is exceeded.
///
/// # Layer placement
/// TODO: guidance on where to place this layer. After CORS, yes.
pub struct RateLimitLayer<K>
where
    K: Eq + Hash + Clone,
{
    governor: Governor<K>,
    key_fn: Arc<dyn Fn() -> K>,
}

impl RateLimitLayer<()> {
    /// Create a rate limiting layer.
    // TODO: We might want to have a global rate limiting layer, and a keyed one, by client IP or
    // something else -- the global one would just be keyed by `()`
    pub fn new(config: RateLimitConfig) -> Self {
        let quota = Quota::with_period(config.period)
            .expect("period guaranteed non-zero by config validation")
            .allow_burst(config.limit);
        let state = Default::default();
        let clock = Default::default();
        let governor = Arc::new(DefaultKeyedRateLimiter::new(quota, state, clock));
        let key_fn = Arc::new(|| ());

        Self { governor, key_fn }
    }
}

impl<K, S> tower::Layer<S> for RateLimitLayer<K>
where
    K: Eq + Hash + Clone,
{
    type Service = RateLimitService<K, S>;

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
/// service will be considered ready but return an error response when called.
#[derive(Clone)]
pub struct RateLimitService<K, S>
where
    K: Eq + Hash + Clone,
{
    governor: Governor<K>,
    key_fn: Arc<dyn Fn() -> K>,
    inner: S,
}

impl<K, S, ReqBody, RespBody> Service<Request<ReqBody>> for RateLimitService<K, S>
where
    K: Eq + Hash + Clone,
    S: Service<Request<ReqBody>, Response = Response<RespBody>>,
    S::Error: Into<BoxError>,
{
    type Response = Response<Either<RespBody, ErrorBody>>;
    type Error = BoxError;
    type Future = ResponseFuture<S::Future>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        // NOTE: For per-user rate limits, we can't check the limit here, we need to know about the
        // request (eg. to extract client IP).
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Request<ReqBody>) -> Self::Future {
        let key = (self.key_fn)(); // TODO: Based on `req`
        match self.governor.check_key(&key) {
            Ok(_) => ResponseFuture::inner(self.inner.call(req)),
            // TODO: need to have more information here to populate how many requests you can still
            // do?
            Err(until) => ResponseFuture::limited(until),
        }
    }
}

pin_project_lite::pin_project! {
    /// Private response future so the enum shape isn't public.
    #[project = ResponseFutureProj]
    enum ResponseFutureShape<Inner> {
        Inner {
            #[pin]
            fut: Inner,
        },
        Limited {
            not_until: NotUntil<QuantaInstant>,
        },
    }
}

pin_project_lite::pin_project! {
    /// Response future for the rate limiting service.
    pub struct ResponseFuture<Inner> {
        #[pin]
        inner: ResponseFutureShape<Inner>,
    }
}

pin_project_lite::pin_project! {
    /// Body type for rate limited responses.
    pub struct ErrorBody {
        #[pin]
        contents: Full<Bytes>,
    }
}

impl ErrorBody {
    fn new(error: BoxError) -> Self {
        match error.to_json() {
            Ok(json) => Self {
                contents: Full::new(
                    serde_json::to_vec(&json)
                        .expect("serializing to vec does not fail")
                        .into(),
                ),
            },
            Err(err) => todo!("handle error: {err}"),
        }
    }
}

impl Body for ErrorBody {
    type Data = <Full<Bytes> as Body>::Data;
    type Error = <Full<Bytes> as Body>::Error;

    fn size_hint(&self) -> http_body::SizeHint {
        self.contents.size_hint()
    }

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        self.project().contents.poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.contents.is_end_stream()
    }
}

impl<Inner> ResponseFuture<Inner> {
    fn inner(fut: Inner) -> Self {
        Self {
            inner: ResponseFutureShape::Inner { fut },
        }
    }

    fn limited(not_until: NotUntil<QuantaInstant>) -> Self {
        Self {
            inner: ResponseFutureShape::Limited { not_until },
        }
    }
}

impl<Inner, RespBody, Error> std::future::Future for ResponseFuture<Inner>
where
    Inner: std::future::Future<Output = Result<Response<RespBody>, Error>>,
    Error: Into<BoxError>,
{
    type Output = Result<Response<Either<RespBody, ErrorBody>>, BoxError>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.project() {
            ResponseFutureProj::Inner { fut } => match ready!(fut.poll(cx)) {
                Ok(response) => Poll::Ready(Ok(response.map(Either::Left))),
                Err(err) => Poll::Ready(Err(err.into())),
            },
            ResponseFutureProj::Limited { not_until } => {
                let now = QuantaClock::default().now();
                let instant = not_until.earliest_possible();
                let retry_after = Duration::from(instant.duration_since(now));
                let body = ErrorBody::new(RateLimitError::RateLimited.into());
                let mut response = Response::new(Either::Right(body));
                *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                response.headers_mut().insert(
                    http::header::RETRY_AFTER,
                    HeaderValue::from_str(&retry_after.as_secs().to_string()).unwrap(),
                );
                Poll::Ready(Ok(response))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RateLimitLayer;
    use apollo_configuration::ParseYamlOptions;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use tower::Layer as _;
    use tower::ServiceExt as _;
    use tower_test::mock;

    #[tokio::test]
    async fn test_burst_rate_limited() {
        let (mock_service, mut handle) = mock::pair();

        fn ok_response() -> Response<&'static str> {
            Response::builder()
                .status(StatusCode::OK)
                .body("ok")
                .unwrap()
        }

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

        let service = RateLimitLayer::new(config).layer(mock_service);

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
        let res = service
            .clone()
            .oneshot(req)
            .await
            .expect("should return a response");
        assert_eq!(
            res.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "should be rate limited"
        );

        drop(service);

        handle_task.await.unwrap();
    }
}
