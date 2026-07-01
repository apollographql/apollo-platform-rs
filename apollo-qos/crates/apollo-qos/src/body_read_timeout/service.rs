//! Tower layers that enforce read deadlines on request and response body streams.

use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;

use apollo_configuration::configuration;
use http::Request;
use http::Response;
use http_body::Body;
use tower::BoxError;
use tower::Layer;
use tower::Service;

use crate::body_read_timeout::timed_body::ResponseTimedBody;
use crate::body_read_timeout::timed_body::TimedBody;
use crate::body_read_timeout::timed_body::TimeoutObserver;
use crate::body_read_timeout::timed_body::TimeoutOutcome;
use crate::error::QosError;
use crate::metrics::ReadTimeoutCounter;
use crate::metrics::ReadTimeoutDirection;

/// Configuration for per-chunk and total body read deadlines.
///
/// Both fields are optional. Omitting a field disables that deadline mode. When both are set,
/// whichever fires first terminates the body read.
///
/// # Example
///
/// ```yaml
/// per_chunk: 5s
/// total: 60s
/// ```
#[configuration]
pub struct ReadTimeoutConfig {
    /// Maximum idle time between consecutive body chunks. Resets after each chunk arrives.
    pub per_chunk: Option<apollo_configuration::types::Duration>,

    /// Maximum total time to stream the full body.
    pub total: Option<apollo_configuration::types::Duration>,
}

/// A layer that enforces per-chunk and total read deadlines on incoming request bodies.
///
/// Wraps each request body in a [`TimedBody`]. If either deadline fires before the body is
/// fully consumed, the response future resolves with a `408 Request Timeout` error.
///
/// Both timeouts are optional and independent; whichever fires first terminates the read.
/// When neither is set, the layer has no effect.
///
/// # Errors
///
/// Returns `QosError::RequestBodyTimeout` when a deadline fires, which the apollo-errors
/// [`ErrorLayer`] formats as a `408 Request Timeout` response.
///
/// [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
#[derive(Clone, Debug)]
pub struct RequestBodyReadTimeoutLayer {
    per_chunk: Option<Duration>,
    total: Option<Duration>,
    counter: ReadTimeoutCounter,
}

impl RequestBodyReadTimeoutLayer {
    /// Creates a layer that enforces the given read deadlines on incoming request bodies.
    ///
    /// Both arguments are optional. When neither is `Some`, the layer has no effect. When both
    /// are `Some`, whichever fires first terminates the read.
    pub fn new(per_chunk: Option<Duration>, total: Option<Duration>) -> Self {
        Self {
            per_chunk,
            total,
            counter: ReadTimeoutCounter::new(ReadTimeoutDirection::Request),
        }
    }
}

impl<S> Layer<S> for RequestBodyReadTimeoutLayer {
    type Service = RequestBodyReadTimeoutService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        RequestBodyReadTimeoutService {
            inner,
            per_chunk: self.per_chunk,
            total: self.total,
            counter: self.counter.clone(),
        }
    }
}

/// Service that wraps incoming request bodies with read deadline enforcement. See
/// [`RequestBodyReadTimeoutLayer`].
#[derive(Clone, Debug)]
pub struct RequestBodyReadTimeoutService<S> {
    inner: S,
    per_chunk: Option<Duration>,
    total: Option<Duration>,
    counter: ReadTimeoutCounter,
}

impl<S, B> Service<Request<B>> for RequestBodyReadTimeoutService<S>
where
    S: Service<Request<TimedBody<B>>>,
    S::Error: Into<BoxError>,
    B: Body,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = RequestBodyTimeoutFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Request<B>) -> Self::Future {
        let (parts, body) = req.into_parts();
        let (timed, observer) =
            TimedBody::new(body, self.per_chunk, self.total, self.counter.clone());
        let new_req = Request::from_parts(parts, timed);
        RequestBodyTimeoutFuture {
            inner: self.inner.call(new_req),
            observer_state: ObserverState::Pending(observer),
        }
    }
}

enum ObserverState {
    Pending(TimeoutObserver),
    Ready(TimeoutOutcome),
}

pin_project_lite::pin_project! {
    /// Response future for [`RequestBodyReadTimeoutService`].
    pub struct RequestBodyTimeoutFuture<F> {
        #[pin]
        inner: F,
        observer_state: ObserverState,
    }
}

impl<F, R, E> std::future::Future for RequestBodyTimeoutFuture<F>
where
    F: std::future::Future<Output = Result<R, E>>,
    E: Into<BoxError>,
{
    type Output = Result<R, BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // Check for an already-fired deadline before doing any other work.
        if check_timeout_fired(this.observer_state, cx) {
            return Poll::Ready(Err(QosError::RequestBodyTimeout.into()));
        }

        let inner_result = this.inner.poll(cx);

        // Re-check so a deadline that fires while the inner future is executing (e.g. because
        // the inner future reads the body and parks on Poll::Pending from it) is caught before
        // returning a stale inner result.
        if check_timeout_fired(this.observer_state, cx) {
            return Poll::Ready(Err(QosError::RequestBodyTimeout.into()));
        }

        inner_result.map(|r| r.map_err(Into::into))
    }
}

/// Drives the observer to a resolved state if possible, then reports whether a deadline fired.
fn check_timeout_fired(state: &mut ObserverState, cx: &mut Context<'_>) -> bool {
    if let ObserverState::Pending(o) = state
        && let Poll::Ready(outcome) = Pin::new(o).poll(cx)
    {
        *state = ObserverState::Ready(outcome);
    }
    matches!(state, ObserverState::Ready(TimeoutOutcome::Fired(_)))
}

/// A layer that enforces per-chunk and total read deadlines on response bodies from an upstream.
///
/// Wraps each response body in a [`ResponseTimedBody`]. If either deadline fires while a caller
/// reads the body, `poll_frame` returns a [`ReadTimeoutError`].
///
/// Both timeouts are optional and independent; whichever fires first terminates the read.
/// When neither is set, the layer has no effect.
///
/// [`ReadTimeoutError`]: crate::body_read_timeout::ReadTimeoutError
#[derive(Clone, Debug)]
pub struct ResponseBodyReadTimeoutLayer {
    per_chunk: Option<Duration>,
    total: Option<Duration>,
    counter: ReadTimeoutCounter,
}

impl ResponseBodyReadTimeoutLayer {
    /// Creates a layer that enforces the given read deadlines on response bodies.
    ///
    /// Both arguments are optional. When neither is `Some`, the layer has no effect. When both
    /// are `Some`, whichever fires first terminates the read.
    pub fn new(per_chunk: Option<Duration>, total: Option<Duration>) -> Self {
        Self {
            per_chunk,
            total,
            counter: ReadTimeoutCounter::new(ReadTimeoutDirection::Response),
        }
    }
}

impl<S> Layer<S> for ResponseBodyReadTimeoutLayer {
    type Service = ResponseBodyReadTimeoutService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        ResponseBodyReadTimeoutService {
            inner,
            per_chunk: self.per_chunk,
            total: self.total,
            counter: self.counter.clone(),
        }
    }
}

/// Service that wraps response bodies with read deadline enforcement. See
/// [`ResponseBodyReadTimeoutLayer`].
#[derive(Clone, Debug)]
pub struct ResponseBodyReadTimeoutService<S> {
    inner: S,
    per_chunk: Option<Duration>,
    total: Option<Duration>,
    counter: ReadTimeoutCounter,
}

impl<S, ReqB, RespB> Service<Request<ReqB>> for ResponseBodyReadTimeoutService<S>
where
    S: Service<Request<ReqB>, Response = Response<RespB>>,
    S::Error: Into<BoxError>,
    RespB: Body,
    RespB::Error: Into<BoxError>,
{
    type Response = Response<ResponseTimedBody<RespB>>;
    type Error = BoxError;
    type Future = ResponseBodyTimeoutFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Request<ReqB>) -> Self::Future {
        ResponseBodyTimeoutFuture {
            inner: self.inner.call(req),
            per_chunk: self.per_chunk,
            total: self.total,
            counter: self.counter.clone(),
        }
    }
}

pin_project_lite::pin_project! {
    /// Response future for [`ResponseBodyReadTimeoutService`].
    pub struct ResponseBodyTimeoutFuture<F> {
        #[pin]
        inner: F,
        per_chunk: Option<Duration>,
        total: Option<Duration>,
        counter: ReadTimeoutCounter,
    }
}

impl<F, RespB, E> std::future::Future for ResponseBodyTimeoutFuture<F>
where
    F: std::future::Future<Output = Result<Response<RespB>, E>>,
    E: Into<BoxError>,
    RespB: Body,
    RespB::Error: Into<BoxError>,
{
    type Output = Result<Response<ResponseTimedBody<RespB>>, BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => Poll::Ready(Err(e.into())),
            Poll::Ready(Ok(resp)) => {
                let (parts, body) = resp.into_parts();
                let timed = ResponseTimedBody::new(
                    body,
                    *this.per_chunk,
                    *this.total,
                    this.counter.clone(),
                );
                Poll::Ready(Ok(Response::from_parts(parts, timed)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    // Compile-time proof that ReadTimeoutCounter is Send + Sync.
    // Counter<u64> wraps Arc<dyn SyncInstrument<T> + Send + Sync>, so the auto-trait impls
    // on public layer and service types that now carry it are preserved.
    #[allow(dead_code)]
    fn assert_counter_send_sync() {
        fn require_send_sync<T: Send + Sync>() {}
        require_send_sync::<crate::metrics::ReadTimeoutCounter>();
    }
    use std::pin::Pin;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;
    use std::time::Duration;

    use apollo_errors::Error as _;
    use bytes::Bytes;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http_body::Body;
    use http_body::Frame;
    use http_body_util::BodyExt as _;
    use http_body_util::Full;
    use tower::Layer as _;
    use tower::ServiceExt as _;

    use super::RequestBodyReadTimeoutLayer;
    use super::ResponseBodyReadTimeoutLayer;
    use crate::body_read_timeout::timed_body::ReadTimeoutError;
    use crate::body_read_timeout::timed_body::TimedBody;
    use crate::error::QosError;

    /// A body that never yields any frames.
    struct StallBody;

    impl Body for StallBody {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            Poll::Pending
        }
    }

    fn ok_response() -> Response<Full<Bytes>> {
        Response::builder()
            .status(StatusCode::OK)
            .body(Full::new(Bytes::from_static(b"ok")))
            .unwrap()
    }

    #[tokio::test]
    async fn request_body_without_deadlines_reads_normally() {
        let service = RequestBodyReadTimeoutLayer::new(None, None).layer(tower::service_fn(
            async |req: Request<TimedBody<Full<Bytes>>>| -> Result<Response<Full<Bytes>>, tower::BoxError> {
                let _ = req.into_body().collect().await?;
                Ok(ok_response())
            },
        ));

        let req = Request::post("/")
            .body(Full::new(Bytes::from_static(b"hello")))
            .unwrap();

        let res = service.oneshot(req).await.expect("should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn request_body_completes_before_deadline_returns_ok() {
        let service = RequestBodyReadTimeoutLayer::new(
            Some(Duration::from_secs(60)),
            Some(Duration::from_secs(120)),
        )
        .layer(tower::service_fn(
            async |req: Request<TimedBody<Full<Bytes>>>| -> Result<Response<Full<Bytes>>, tower::BoxError> {
                let _ = req.into_body().collect().await?;
                Ok(ok_response())
            },
        ));

        let req = Request::post("/")
            .body(Full::new(Bytes::from_static(b"fast payload")))
            .unwrap();

        let res = service.oneshot(req).await.expect("should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn request_per_chunk_timeout_short_circuits_with_408() {
        tokio::time::pause();

        let service = RequestBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None).layer(
            tower::service_fn(
                async |req: Request<TimedBody<StallBody>>|
                    -> Result<Response<Full<Bytes>>, tower::BoxError> {
                    // Tries to drain the body — stalls indefinitely on StallBody.
                    let _ = req.into_body().collect().await?;
                    Ok(ok_response())
                },
            ),
        );

        let req = Request::post("/").body(StallBody).unwrap();
        let fut = service.oneshot(req);
        let mut fut = std::pin::pin!(fut);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // First poll arms the per-chunk timer and parks on the stalled body.
        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(6)).await;

        // Second poll: body is still stalled; timer has expired; observer fires; 408 returned.
        let result = fut.as_mut().poll(&mut cx);
        let err = match result {
            Poll::Ready(Err(e)) => e,
            other => panic!("expected 408 error, got {other:?}"),
        };

        let qos_err = err.downcast::<QosError>().expect("should be QosError");
        assert_eq!(qos_err.http_status(), StatusCode::REQUEST_TIMEOUT);
    }

    #[tokio::test]
    async fn request_total_timeout_short_circuits_with_408() {
        tokio::time::pause();

        let service =
            RequestBodyReadTimeoutLayer::new(None, Some(Duration::from_secs(30))).layer(
                tower::service_fn(
                    async |req: Request<TimedBody<StallBody>>|
                        -> Result<Response<Full<Bytes>>, tower::BoxError> {
                        let _ = req.into_body().collect().await?;
                        Ok(ok_response())
                    },
                ),
            );

        let req = Request::post("/").body(StallBody).unwrap();
        let fut = service.oneshot(req);
        let mut fut = std::pin::pin!(fut);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(31)).await;

        let result = fut.as_mut().poll(&mut cx);
        let err = match result {
            Poll::Ready(Err(e)) => e,
            other => panic!("expected 408 error, got {other:?}"),
        };

        let qos_err = err.downcast::<QosError>().expect("should be QosError");
        assert_eq!(qos_err.http_status(), StatusCode::REQUEST_TIMEOUT);
    }

    #[tokio::test]
    async fn request_timeout_short_circuits_while_inner_blocked_on_body() {
        // The timeout fires between outer polls; the pre-inner-poll check catches it and returns
        // 408 without polling the stalled inner service again.
        tokio::time::pause();

        let service = RequestBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None).layer(
            tower::service_fn(
                async |req: Request<TimedBody<StallBody>>|
                    -> Result<Response<Full<Bytes>>, tower::BoxError> {
                    let _ = req.into_body().collect().await?;
                    unreachable!("StallBody parks the future; the inner service never resolves");
                },
            ),
        );

        let req = Request::post("/").body(StallBody).unwrap();
        let fut = service.oneshot(req);
        let mut fut = std::pin::pin!(fut);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(6)).await;

        let result = fut.as_mut().poll(&mut cx);
        let err = match result {
            Poll::Ready(Err(e)) => e,
            other => panic!("expected 408 error, got {other:?}"),
        };
        assert_eq!(
            err.downcast::<QosError>().unwrap().http_status(),
            StatusCode::REQUEST_TIMEOUT,
        );
    }

    #[tokio::test]
    async fn layer_is_clone_and_debug() {
        let layer = RequestBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None);
        let _cloned = layer.clone();
        let _debug = format!("{layer:?}");
    }

    #[tokio::test]
    async fn response_body_without_deadlines_reads_normally() {
        let service = ResponseBodyReadTimeoutLayer::new(None, None).layer(tower::service_fn(
            async |_req: Request<Full<Bytes>>| -> Result<Response<Full<Bytes>>, Infallible> {
                Ok(ok_response())
            },
        ));

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("service should succeed");

        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes, b"ok".as_slice());
    }

    #[tokio::test]
    async fn response_body_per_chunk_timeout_propagates_error() {
        tokio::time::pause();

        let service = ResponseBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None).layer(
            tower::service_fn(
                async |_req: Request<Full<Bytes>>| -> Result<Response<StallBody>, Infallible> {
                    Ok(Response::new(StallBody))
                },
            ),
        );

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("service should succeed");

        let mut body = std::pin::pin!(resp.into_body());
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // First poll arms the per-chunk timer.
        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(6)).await;

        // Second poll: timer expired; body returns the timeout error.
        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected timeout error, got {other:?}"),
        };

        assert!(
            err.downcast::<ReadTimeoutError>().is_ok(),
            "error should be ReadTimeoutError"
        );
    }

    #[tokio::test]
    async fn response_body_total_timeout_propagates_error() {
        tokio::time::pause();

        let service = ResponseBodyReadTimeoutLayer::new(None, Some(Duration::from_secs(30))).layer(
            tower::service_fn(
                async |_req: Request<Full<Bytes>>| -> Result<Response<StallBody>, Infallible> {
                    Ok(Response::new(StallBody))
                },
            ),
        );

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("service should succeed");

        let mut body = std::pin::pin!(resp.into_body());
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(31)).await;

        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected timeout error, got {other:?}"),
        };

        assert!(
            err.downcast::<ReadTimeoutError>().is_ok(),
            "error should be ReadTimeoutError"
        );
    }

    #[tokio::test]
    async fn response_body_completes_before_deadline_reads_normally() {
        tokio::time::pause();

        let service = ResponseBodyReadTimeoutLayer::new(
            Some(Duration::from_secs(60)),
            Some(Duration::from_secs(120)),
        )
        .layer(tower::service_fn(
            async |_req: Request<Full<Bytes>>| -> Result<Response<Full<Bytes>>, Infallible> {
                Ok(ok_response())
            },
        ));

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("should succeed");

        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes, b"ok".as_slice());
    }

    #[tokio::test]
    async fn response_layer_is_clone_and_debug() {
        let layer = ResponseBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None);
        let _cloned = layer.clone();
        let _debug = format!("{layer:?}");
    }

    #[tokio::test]
    async fn request_per_chunk_timeout_emits_metric() {
        tokio::time::pause();
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let service = RequestBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None).layer(
            tower::service_fn(
                async |req: Request<TimedBody<StallBody>>|
                    -> Result<Response<Full<Bytes>>, tower::BoxError> {
                    let _ = req.into_body().collect().await?;
                    Ok(ok_response())
                },
            ),
        );

        let req = Request::post("/").body(StallBody).unwrap();
        let fut = service.oneshot(req);
        let mut fut = std::pin::pin!(fut);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Ready(Err(_))));

        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.body.read.timeout
          description: Number of body reads terminated by a read deadline
          unit: "{timeout}"
          data:
            type: Sum
            data_points:
              - attributes:
                  direction: request
                  timeout.type: per_chunk
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn request_total_timeout_emits_metric() {
        tokio::time::pause();
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let service =
            RequestBodyReadTimeoutLayer::new(None, Some(Duration::from_secs(30))).layer(
                tower::service_fn(
                    async |req: Request<TimedBody<StallBody>>|
                        -> Result<Response<Full<Bytes>>, tower::BoxError> {
                        let _ = req.into_body().collect().await?;
                        Ok(ok_response())
                    },
                ),
            );

        let req = Request::post("/").body(StallBody).unwrap();
        let fut = service.oneshot(req);
        let mut fut = std::pin::pin!(fut);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(31)).await;
        assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Ready(Err(_))));

        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.body.read.timeout
          description: Number of body reads terminated by a read deadline
          unit: "{timeout}"
          data:
            type: Sum
            data_points:
              - attributes:
                  direction: request
                  timeout.type: total
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn response_per_chunk_timeout_emits_metric() {
        tokio::time::pause();
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let service = ResponseBodyReadTimeoutLayer::new(Some(Duration::from_secs(5)), None).layer(
            tower::service_fn(
                async |_req: Request<Full<Bytes>>| -> Result<Response<StallBody>, Infallible> {
                    Ok(Response::new(StallBody))
                },
            ),
        );

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("service should succeed");

        let mut body = std::pin::pin!(resp.into_body());
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(matches!(
            body.as_mut().poll_frame(&mut cx),
            Poll::Ready(Some(Err(_)))
        ));

        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.body.read.timeout
          description: Number of body reads terminated by a read deadline
          unit: "{timeout}"
          data:
            type: Sum
            data_points:
              - attributes:
                  direction: response
                  timeout.type: per_chunk
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn response_total_timeout_emits_metric() {
        tokio::time::pause();
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let service = ResponseBodyReadTimeoutLayer::new(None, Some(Duration::from_secs(30))).layer(
            tower::service_fn(
                async |_req: Request<Full<Bytes>>| -> Result<Response<StallBody>, Infallible> {
                    Ok(Response::new(StallBody))
                },
            ),
        );

        let req = Request::get("/").body(Full::new(Bytes::new())).unwrap();
        let resp = service.oneshot(req).await.expect("service should succeed");

        let mut body = std::pin::pin!(resp.into_body());
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(31)).await;
        assert!(matches!(
            body.as_mut().poll_frame(&mut cx),
            Poll::Ready(Some(Err(_)))
        ));

        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.qos.body.read.timeout
          description: Number of body reads terminated by a read deadline
          unit: "{timeout}"
          data:
            type: Sum
            data_points:
              - attributes:
                  direction: response
                  timeout.type: total
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }
}
