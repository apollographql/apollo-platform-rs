//! Provides a global concurrency limiting tower layer.

use apollo_errors::Error;
use apollo_errors::miette;
use http::Request;
use http::Response;
use http::StatusCode;
use http_body_util::Either;
use tower::BoxError;
use tower::Layer;
use tower::Service;
use tower::limit::concurrency::GlobalConcurrencyLimitLayer;

use crate::response::ErrorBody;
use crate::response::ResponseFuture;

// We'll have to manually build an error response in the rate limit layer,
// because we need to specify headers (unsupported by ErrorLayer). The
// response format will be hardcoded for now `.to_json()` but can be negotiated
// in the future when apollo-errors adds support.
#[derive(Debug, Error, miette::Diagnostic)]
enum ConcurrencyLimitError {
    #[error("Service unavailable")]
    #[diagnostic(code(qos::concurrency_limited))]
    Limited,
}

/// A layer that applies a global concurrency limit, and blocks requests when this many requests
/// are already in flight.
///
/// # Layer placement
/// TODO: guidance on where to place this layer. After CORS, before rate limiting?
pub struct ConcurrencyLimitLayer {
    limit: usize,
}

impl ConcurrencyLimitLayer {
    /// Create a concurrency limiting layer.
    pub fn new(limit: usize) -> Self {
        Self { limit }
    }
}

impl<S> Layer<S> for ConcurrencyLimitLayer {
    type Service = ConcurrencyLimit<tower::limit::ConcurrencyLimit<S>>;

    fn layer(&self, inner: S) -> Self::Service {
        // We can use Tower's built-in global concurrency limit, and just apply custom error
        // handling.
        ConcurrencyLimit::new(GlobalConcurrencyLimitLayer::new(self.limit).layer(inner))
    }
}

/// Service that rejects requests when the inner (concurrency-limited) service is not ready.
#[derive(Clone)]
pub struct ConcurrencyLimit<S> {
    inner: S,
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

impl<S, ReqBody, RespBody> Service<Request<ReqBody>> for ConcurrencyLimit<S>
where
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
        self.is_ready = self.inner.poll_ready(cx).is_ready();
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request<ReqBody>) -> Self::Future {
        if self.is_ready {
            ResponseFuture::inner(self.inner.call(req))
        } else {
            let body = ErrorBody::new(ConcurrencyLimitError::Limited.into());
            let mut response = Response::new(body);
            *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
            ResponseFuture::error(response)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::ConcurrencyLimitLayer;
    use futures::future::join_all;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use tower::Layer as _;
    use tower::ServiceExt as _;
    use tower_test::mock;

    #[tokio::test]
    async fn test_concurrency_limited() {
        let (mock_service, mut handle) = mock::pair();

        fn ok_response() -> Response<&'static str> {
            Response::builder()
                .status(StatusCode::OK)
                .body("ok")
                .unwrap()
        }

        // 10 requests should reach the inner service,
        // the 11th concurrent request should be rejected.
        let expected_calls = 10;

        let handle_task = tokio::spawn(async move {
            for _ in 0..expected_calls {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                // Spend some time so we don't release the concurrency count too early
                tokio::time::sleep(Duration::from_millis(50)).await;
                send_response.send_response(ok_response());
            }

            // We need to await the next request, so that the mock service can still be readied,
            // but we also assert that there is no next request, which
            assert!(handle.next_request().await.is_none());
        });

        let service = ConcurrencyLimitLayer::new(expected_calls).layer(mock_service);

        let responses = join_all((0..expected_calls * 2).map(async |_| {
            let req = Request::get("/").body(()).unwrap();
            service
                .clone()
                .oneshot(req)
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

        drop(service);

        handle_task.await.unwrap();
    }
}
