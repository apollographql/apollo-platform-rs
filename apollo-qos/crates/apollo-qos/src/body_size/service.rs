//! Tower [`Layer`]/[`Service`] pair that rejects oversized request bodies with `413`.

use std::pin::Pin;
use std::task::Context;
use std::task::Poll;

use http::Request;
use http_body::Body;
use tower::BoxError;
use tower::Layer;
use tower::Service;

use crate::body_size::limited_body::BodyLimitObserver;
use crate::body_size::limited_body::LimitedBody;
use crate::body_size::limited_body::ObserverOutcome;
use crate::error::QosError;

/// A layer that wraps incoming request bodies in a [`LimitedBody`] and short-circuits with
/// [`HTTP 413`] the moment the cumulative request body byte count exceeds the configured limit.
///
/// Unlike `tower-http`'s `RequestBodyLimitLayer`, this layer does **not** require the inner
/// service or any downstream reader to observe and propagate a body-size error. As soon as the
/// wrapper records the threshold crossing, the layer's response future resolves to `413` and the
/// inner service's result is discarded.
///
/// # Layer placement
///
/// `BodySizeLimitLayer` returns an error when the body exceeds the limit and must be placed
/// **after** the apollo-errors [ErrorLayer] so the error is formatted into a response. If you
/// have web browser clients, the layer and the [ErrorLayer] should be placed **after** the
/// [CorsLayer] so browser clients can read the error response.
///
/// The layer must also be placed before any layer or service that reads the request body, since
/// the byte count is recorded as the wrapped body is polled.
///
/// # Example
///
/// ```rust
/// use apollo_errors::tower_http::ErrorLayer;
/// use apollo_qos::body_size::BodySizeLimitLayer;
/// use apollo_qos::body_size::LimitedBody;
/// use bytes::Bytes;
/// use http::Request;
/// use http::Response;
/// use http_body_util::Full;
/// use tower::ServiceBuilder;
///
/// // Reject any request whose body exceeds 1 MiB.
/// let layer = BodySizeLimitLayer::new(1024 * 1024);
///
/// // The inner service receives requests whose body has been wrapped in `LimitedBody`.
/// let service = tower::service_fn(async |_req: Request<LimitedBody<Full<Bytes>>>| {
///     Ok::<_, tower::BoxError>(Response::new(Full::new(Bytes::from_static(b"ok"))))
/// });
///
/// let _service = ServiceBuilder::new()
///     // Format errors (including the body-too-large rejection) into HTTP responses.
///     .layer(ErrorLayer::new())
///     .layer(layer)
///     .service(service);
/// ```
///
/// [HTTP 413]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/413
/// [CorsLayer]: apollo_cors::CorsLayer
/// [ErrorLayer]: apollo_errors::tower_http::ErrorLayer
#[derive(Clone, Debug)]
pub struct BodySizeLimitLayer {
    max_bytes: u64,
}

impl BodySizeLimitLayer {
    /// Create a body size limiting layer that rejects any request whose body exceeds `max_bytes`.
    ///
    /// `max_bytes` is the inclusive upper bound: a body whose total data byte count is exactly
    /// `max_bytes` is allowed; one byte more is rejected with `413 Payload Too Large`.
    pub fn new(max_bytes: u64) -> Self {
        Self { max_bytes }
    }
}

impl<S> Layer<S> for BodySizeLimitLayer {
    type Service = BodySizeLimitService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        BodySizeLimitService {
            inner,
            max_bytes: self.max_bytes,
        }
    }
}

/// Service that wraps incoming request bodies in a [`LimitedBody`] and short-circuits with
/// `413 Payload Too Large` when the byte count exceeds the configured limit. See
/// [`BodySizeLimitLayer`].
#[derive(Clone, Debug)]
pub struct BodySizeLimitService<S> {
    inner: S,
    max_bytes: u64,
}

impl<S, B> Service<Request<B>> for BodySizeLimitService<S>
where
    S: Service<Request<LimitedBody<B>>>,
    S::Error: Into<BoxError>,
    B: Body,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = ResponseFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, req: Request<B>) -> Self::Future {
        let (parts, body) = req.into_parts();
        let (limited, observer) = LimitedBody::new(body, self.max_bytes);
        let new_req = Request::from_parts(parts, limited);
        ResponseFuture {
            inner: self.inner.call(new_req),
            state: ObserverState::Pending(observer),
        }
    }
}

enum ObserverState {
    Pending(BodyLimitObserver),
    Ready(ObserverOutcome),
}

pin_project_lite::pin_project! {
    /// Response future for [`BodySizeLimitService`].
    pub struct ResponseFuture<F> {
        #[pin]
        inner: F,
        state: ObserverState,
    }
}

impl<F, R, E> std::future::Future for ResponseFuture<F>
where
    F: std::future::Future<Output = Result<R, E>>,
    E: Into<BoxError>,
{
    type Output = Result<R, BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // Check whether the body has already crossed the threshold before doing any other work.
        if check_threshold_exceeded(this.state, cx) {
            return Poll::Ready(Err(QosError::BodyTooLarge.into()));
        }

        let inner_result = this.inner.poll(cx);

        // Re-check so a threshold crossing wins over an `Ok` from an inner service that resolved
        // via a path independent of body consumption (e.g. racing the body against a timer or
        // header future in a `select!`) while the body itself was parked on `Pending`.
        if check_threshold_exceeded(this.state, cx) {
            return Poll::Ready(Err(QosError::BodyTooLarge.into()));
        }

        inner_result.map(|r| r.map_err(Into::into))
    }
}

/// Drives the observer to a resolved state if possible, then reports whether the byte threshold
/// has been crossed.
fn check_threshold_exceeded(state: &mut ObserverState, cx: &mut Context<'_>) -> bool {
    if let ObserverState::Pending(o) = state
        && let Poll::Ready(outcome) = Pin::new(o).poll(cx)
    {
        *state = ObserverState::Ready(outcome);
    }
    matches!(state, ObserverState::Ready(ObserverOutcome::Exceeded))
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::time::Duration;

    use apollo_errors::Error as _;
    use apollo_errors::tower_http::ErrorLayer;
    use bytes::Bytes;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http_body::Body;
    use http_body_util::BodyExt as _;
    use http_body_util::Full;
    use tower::Layer as _;
    use tower::ServiceBuilder;
    use tower::ServiceExt as _;

    use super::BodySizeLimitLayer;
    use crate::body_size::LimitedBody;
    use crate::error::QosError;

    fn ok_response() -> Response<Full<Bytes>> {
        Response::builder()
            .status(StatusCode::OK)
            .body(Full::new(Bytes::from_static(b"ok")))
            .unwrap()
    }

    /// A service that fully drains the incoming body before responding `200 OK`.
    fn drain_and_ok_service<B>() -> impl tower::Service<
        Request<B>,
        Response = Response<Full<Bytes>>,
        Error = tower::BoxError,
        Future = impl Send,
    > + Clone
    where
        B: Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<tower::BoxError>,
    {
        tower::service_fn(async |req: Request<B>| {
            let _ = req
                .into_body()
                .collect()
                .await
                .map_err(Into::<tower::BoxError>::into)?;
            Ok::<_, tower::BoxError>(ok_response())
        })
    }

    #[tokio::test]
    async fn under_limit_passes_through_unchanged() {
        let layer = BodySizeLimitLayer::new(1024);
        let service = layer.layer(drain_and_ok_service());

        let body = Full::new(Bytes::from_static(b"small payload"));
        let req = Request::post("/").body(body).unwrap();

        let res = service.oneshot(req).await.expect("should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn exactly_at_limit_passes_through() {
        let payload: &[u8] = b"hello";
        let layer = BodySizeLimitLayer::new(payload.len() as u64);
        let service = layer.layer(drain_and_ok_service());

        let req = Request::post("/")
            .body(Full::new(Bytes::copy_from_slice(payload)))
            .unwrap();

        let res = service.oneshot(req).await.expect("should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn over_limit_rejected_with_413() {
        let layer = BodySizeLimitLayer::new(4);
        let service = layer.layer(drain_and_ok_service());

        let req = Request::post("/")
            .body(Full::new(Bytes::from_static(b"too much data")))
            .unwrap();

        let err = service
            .oneshot(req)
            .await
            .expect_err("oversized body should be rejected");

        let err = err
            .downcast::<QosError>()
            .expect("should be a QosError::BodyTooLarge");
        assert_eq!(err.http_status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn over_limit_short_circuits_while_inner_blocked_on_body() {
        // Once the threshold is crossed, `LimitedBody` returns `Pending` forever, so an inner
        // service that consumes the body is parked indefinitely. The outer layer must still
        // resolve with 413 without waiting for the inner service to make progress.
        let layer = BodySizeLimitLayer::new(4);
        let service = layer.layer(tower::service_fn(
            async |req: Request<LimitedBody<Full<Bytes>>>|
                -> Result<Response<Full<Bytes>>, tower::BoxError> {
                let mut body = std::pin::pin!(req.into_body());
                while let Some(frame) = body.as_mut().frame().await {
                    let _ = frame;
                }
                unreachable!("LimitedBody pauses past the threshold; inner never observes None");
            },
        ));

        let req = Request::post("/")
            .body(Full::new(Bytes::from_static(b"too much data")))
            .unwrap();

        let result = tokio::time::timeout(Duration::from_secs(1), service.oneshot(req))
            .await
            .expect("layer must short-circuit while inner service is stuck on body");
        let err = result.expect_err("should be rejected");
        let err = err.downcast::<QosError>().unwrap();
        assert_eq!(err.http_status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn rejected_future_keeps_returning_413_on_subsequent_polls() {
        // Polling a future after it has returned `Ready` is a contract violation, but the layer
        // defends against it by keeping the rejection state and continuing to return 413 rather
        // than panicking or producing a stale inner response.
        use std::future::Future;
        use std::task::Context;
        use std::task::Poll;
        use std::task::Waker;
        use tower::Service as _;

        // Use an inline `service_fn` so the inner future's concrete type carries its `Future`
        // bound through (the shared `drain_and_ok_service` helper hides it behind `impl Send`).
        let mut service = BodySizeLimitLayer::new(4).layer(tower::service_fn(
            async |req: Request<LimitedBody<Full<Bytes>>>|
                -> Result<Response<Full<Bytes>>, tower::BoxError> {
                let _ = req.into_body().collect().await?;
                Ok(ok_response())
            },
        ));
        let req = Request::post("/")
            .body(Full::new(Bytes::from_static(b"too much data")))
            .unwrap();

        let fut = service.ready().await.expect("service ready").call(req);
        let mut fut = std::pin::pin!(fut);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // Drive the future to its rejection. Yielding between polls lets the body's threshold
        // signal propagate to the response future.
        let first = loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(r) => break r,
                Poll::Pending => tokio::task::yield_now().await,
            }
        };
        let err = first
            .expect_err("first poll should reject with 413")
            .downcast::<QosError>()
            .unwrap();
        assert_eq!(err.http_status(), StatusCode::PAYLOAD_TOO_LARGE);

        // Polling the resolved future again must keep yielding the same rejection rather than
        // panicking or reverting to `Pending`.
        let Poll::Ready(second) = fut.as_mut().poll(&mut cx) else {
            panic!("resolved future must not revert to Pending");
        };
        let err = second
            .expect_err("subsequent poll should still reject with 413")
            .downcast::<QosError>()
            .unwrap();
        assert_eq!(err.http_status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn rejection_response_shape_via_error_layer() {
        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(BodySizeLimitLayer::new(4))
            .service(drain_and_ok_service());

        let json_request = Request::post("/")
            .header(http::header::ACCEPT, "application/json")
            .body(Full::new(Bytes::from_static(b"too much data")))
            .unwrap();

        let res = service
            .clone()
            .oneshot(json_request)
            .await
            .expect("ErrorLayer should turn the rejection into a response");
        assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);

        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("body should be json");
        assert_eq!(
            json,
            serde_json::json!({
                "error": "qos::body_too_large",
                "message": "Request body too large",
            }),
        );

        let text_request = Request::post("/")
            .header(http::header::ACCEPT, "text/plain")
            .body(Full::new(Bytes::from_static(b"too much data")))
            .unwrap();

        let res = service.oneshot(text_request).await.unwrap();
        assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let text = std::str::from_utf8(&bytes).expect("body should be utf-8");
        assert_eq!(text, "[qos::body_too_large] Request body too large");
    }

    #[tokio::test]
    async fn empty_body_is_allowed_with_zero_limit() {
        let layer = BodySizeLimitLayer::new(0);
        let service = layer.layer(drain_and_ok_service());

        let req = Request::post("/").body(Full::new(Bytes::new())).unwrap();

        let res = service.oneshot(req).await.expect("should succeed");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn layer_is_clone_and_debug() {
        let layer = BodySizeLimitLayer::new(1024);
        let _cloned = layer.clone();
        let _debug = format!("{layer:?}");
    }

    #[tokio::test]
    async fn service_is_clone_and_debug() {
        let service = BodySizeLimitLayer::new(1024).layer(tower::service_fn(
            async |_req: Request<LimitedBody<Full<Bytes>>>| Ok::<_, Infallible>(ok_response()),
        ));
        let _cloned = service.clone();
        let _debug = format!("{service:?}");
    }
}
