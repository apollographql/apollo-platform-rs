//! Provides a global concurrency limiting tower layer.

use apollo_errors::Error as _;
use http::Request;
use http::Response;
use http::StatusCode;
use http_body_util::Either;
use std::num::NonZeroUsize;
use std::task::Poll;
use tower::BoxError;
use tower::Layer;
use tower::Service;
use tower::limit::concurrency::GlobalConcurrencyLimitLayer;

use crate::error::QosError;
use crate::response::ErrorBody;
use crate::response::ResponseFuture;

/// A layer that applies a global concurrency limit, and blocks requests with [HTTP 503] when this many
/// requests are already in flight.
///
/// # Layer placement
/// Concurrency limiting is security-critical and should be placed towards the front of your layer stack.
///
/// But if you have web browser clients, the concurrency limiting layer should be placed **after** the
/// [CorsLayer]. `ConcurrencyLimitLayer` can short-circuit with a response, and browser clients would not
/// be able to understand the response if [CorsLayer] is not applied in front.
///
/// [HTTP 503]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/503
/// [CorsLayer]: apollo_cors::CorsLayer
pub struct ConcurrencyLimitLayer {
    limit: NonZeroUsize,
}

impl ConcurrencyLimitLayer {
    /// Create a concurrency limiting layer.
    pub fn new(limit: NonZeroUsize) -> Self {
        Self { limit }
    }
}

impl<S> Layer<S> for ConcurrencyLimitLayer {
    type Service = ConcurrencyLimit<tower::limit::ConcurrencyLimit<S>>;

    fn layer(&self, inner: S) -> Self::Service {
        // We can use Tower's built-in global concurrency limit, and just apply custom error
        // handling.
        ConcurrencyLimit::new(GlobalConcurrencyLimitLayer::new(self.limit.get()).layer(inner))
    }
}

/// Service that rejects requests when the inner (concurrency-limited) service is not ready.
pub struct ConcurrencyLimit<S> {
    inner: S,
    // TODO: test that this is *not* carried over in a Clone (right now it is but this is BROKEN!!)
    is_ready: bool,
}

impl<S> ConcurrencyLimit<S> {
    fn new(inner: S) -> Self {
        Self {
            inner,
            is_ready: false,
        }
    }
}

impl<S: Clone> Clone for ConcurrencyLimit<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            is_ready: false,
        }
    }
}

impl<S, ReqBody, RespBody> Service<Request<ReqBody>> for ConcurrencyLimit<S>
where
    S: Service<Request<ReqBody>, Response = Response<RespBody>>,
    S::Error: Into<BoxError>,
{
    type Response = Response<Either<RespBody, ErrorBody>>;
    type Error = BoxError;
    type Future = ResponseFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.is_ready = match self.inner.poll_ready(cx) {
            Poll::Pending => false,
            Poll::Ready(Ok(())) => true,
            Poll::Ready(Err(err)) => return Poll::Ready(Err(err.into())),
        };
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request<ReqBody>) -> Self::Future {
        if std::mem::replace(&mut self.is_ready, false) {
            ResponseFuture::inner(self.inner.call(req))
        } else {
            // Build an error response
            // XXX(@goto-bus-stop): will follow up to add support for this (with content
            // negotiation) in apollo-errors
            let error = QosError::Overloaded;
            let status = StatusCode::from_u16(error.http_status())
                .expect("guaranteed valid by apollo-errors-derive");
            let body = ErrorBody::new(error.into());
            let mut response = Response::new(body);
            *response.status_mut() = status;

            ResponseFuture::short_circuit(response)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ConcurrencyLimitLayer;
    use futures::future::join_all;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http_body_util::BodyExt as _;
    use std::num::NonZeroUsize;
    use std::sync::Arc;
    use tokio::sync::Barrier;
    use tower::Layer as _;
    use tower::Service as _;
    use tower::ServiceExt as _;
    use tower_test::mock;

    fn ok_response() -> Response<String> {
        Response::builder()
            .status(StatusCode::OK)
            // Owned `String` implements Body
            .body("ok".to_string())
            .unwrap()
    }

    #[tokio::test]
    async fn test_concurrency_limited() {
        let (mock_service, mut handle) = mock::pair();

        let req = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        // 10 requests should reach the inner service,
        // the 11th concurrent request should be rejected.
        let expected_calls = 10;

        let barrier = Arc::new(Barrier::new(expected_calls));
        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                let barrier = barrier.clone();
                tokio::task::spawn(async move {
                    // Use the barrier to ensure that all requests are in-flight at the same time
                    barrier.wait().await;
                    send_response.send_response(ok_response());
                });
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request, which
            assert!(handle.next_request().await.is_none());
        });

        let service = ConcurrencyLimitLayer::new(NonZeroUsize::new(expected_calls).unwrap())
            .layer(mock_service);

        let responses = join_all((0..expected_calls * 2).map(async |_| {
            service
                .clone()
                .oneshot(req.clone())
                .await
                .expect("service call should not error")
        }))
        .await;

        let (successes, errors) = responses
            .into_iter()
            .partition::<Vec<_>, _>(|res| res.status() == StatusCode::OK);

        assert_eq!(successes.len(), expected_calls);
        for error in errors {
            assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);

            let bytes = error
                .into_body()
                .collect()
                .await
                .expect("should receive full body")
                .to_bytes();

            let json: serde_json::Value =
                serde_json::from_slice(&bytes).expect("body should be json");
            assert_eq!(
                json,
                serde_json::json!({
                  "error": "qos::overloaded",
                  "message": "Service unavailable"
                })
            );
        }

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_concurrency_limit_drains() {
        let (mock_service, mut handle) = mock::pair();

        // 5 requests should reach the inner service,
        // the 6th concurrent request should be rejected.
        let expected_calls = 5;

        let barrier = Arc::new(Barrier::new(expected_calls));
        let handle_task = tokio::spawn(async move {
            // 5 requests (+ 5 dropped), then 5 more requests
            for _ in 0..expected_calls * 2 {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                let barrier = barrier.clone();
                tokio::task::spawn(async move {
                    // Use the barrier to ensure that all requests are in-flight at the same time
                    barrier.wait().await;
                    send_response.send_response(ok_response());
                });
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request, which
            assert!(handle.next_request().await.is_none());
        });

        let service = ConcurrencyLimitLayer::new(NonZeroUsize::new(expected_calls).unwrap())
            .layer(mock_service);

        let req = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        {
            let responses = join_all((0..expected_calls * 2).map(async |_| {
                service
                    .clone()
                    .oneshot(req.clone())
                    .await
                    .expect("service call should not error")
            }))
            .await;

            let (successes, errors) = responses
                .into_iter()
                .partition::<Vec<_>, _>(|res| res.status() == StatusCode::OK);

            assert_eq!(successes.len(), expected_calls);
            for error in errors {
                assert_eq!(error.status(), StatusCode::SERVICE_UNAVAILABLE);
            }
        }

        // After consuming responses, we should be able to send more requests again
        join_all((0..expected_calls).map(async |_| {
            let response = service
                .clone()
                .oneshot(req.clone())
                .await
                .expect("service call should not error");
            assert_eq!(response.status(), StatusCode::OK);
        }))
        .await;

        drop(service);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_clone_is_unready() {
        let (mock_service, mut handle) = mock::pair();

        fn ok_response() -> Response<&'static str> {
            Response::builder()
                .status(StatusCode::OK)
                .body("ok")
                .unwrap()
        }

        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            send_response.send_response(ok_response());
        });

        let mut service =
            ConcurrencyLimitLayer::new(NonZeroUsize::new(10).unwrap()).layer(mock_service);
        let readied = service.ready().await.unwrap();
        let mut unready = readied.clone();

        readied.call(Request::new(())).await.unwrap();

        // This test relies on subtle internal details of the `ConcurrencyLimit` service,
        // so it might have to be rewritten when changes are made to the implementation.
        // If service readiness was carried over in a Clone, the `ConcurrencyLimit` service would
        // call into tower's `GlobalConcurrencyLimitLayer`, and this would panic. When the
        // `ConcurrencyLimit` service (or its inner service) is not readied, it instead returns a
        // response immediately. So we are asserting that the cloned service returns a response
        // immediately, implying that readiness state was correctly _not_ cloned.
        let response = unready.call(Request::new(())).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        handle_task.await.unwrap();
    }
}
