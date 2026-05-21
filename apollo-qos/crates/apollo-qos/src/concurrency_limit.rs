//! Provides a global concurrency limiting tower layer.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::task::Poll;

use apollo_opentelemetry::tower::TracedFuture;
use opentelemetry::KeyValue;
use tokio::sync::Semaphore;
use tower::BoxError;
use tower::Layer;
use tower::Service;
use tower::limit::concurrency::GlobalConcurrencyLimitLayer;

use crate::error::QosError;
use crate::metrics::LimitCounter;
use crate::response::ResponseFuture;

/// Name of the span opened per request by [`ConcurrencyLimit`].
const SPAN_NAME: &str = "apollo.qos.concurrency_limit";
/// `name` attribute on the per-request span.
const ATTR_NAME: &str = "apollo.qos.concurrency_limit.name";
/// Marks a rejection on the per-request span.
const EXCEEDED_ATTR: &str = "apollo.qos.concurrency_limit.exceeded";

/// A layer that applies a global concurrency limit, and blocks requests with [HTTP 503] when this many
/// requests are already in flight.
///
/// # Observability
///
/// Every request opens an `apollo.qos.concurrency_limit` span carrying
/// `apollo.qos.concurrency_limit.name = <name>`. On rejection the span additionally
/// records `apollo.qos.concurrency_limit.exceeded = true`. Every request also
/// increments the shared `apollo.platform.qos.limits.requests` counter with
/// `limit.kind = "concurrency"`, `limit.name = <name>`, and
/// `limit.status = "accepted"` or `"rejected"`.
///
/// # Layer placement
/// Concurrency limiting is security-critical and should be placed towards the front of your layer stack.
///
/// The `ConcurrencyLimitLayer` returns an error when the concurrency limit is reached. It must be placed
/// **after** the apollo-errors [ErrorLayer].
///
/// If you have web browser clients, the concurrency limiting layer and the [ErrorLayer] should be placed
/// **after** the [CorsLayer]. `ConcurrencyLimitLayer` can short-circuit with a response, and browser
/// clients would not be able to understand the response if [CorsLayer] is not applied in front.
///
/// # Example
/// ```rust
/// use apollo_errors::tower_http::ErrorLayer;
/// use apollo_qos::concurrency_limit::ConcurrencyLimitLayer;
/// use http::Request;
/// use http::Response;
/// use tower::Layer as _;
/// use tower::ServiceBuilder;
/// use std::num::NonZeroUsize;
///
/// // Allow 50 in-flight requests at once, shared across all services built from this layer
/// let concurrency_layer = ConcurrencyLimitLayer::new("server", NonZeroUsize::new(50).unwrap());
///
/// let service_a = tower::service_fn(async |_req: &Request<()>| {
///     Ok::<_, tower::BoxError>(Response::new("a".to_string()))
/// });
/// let service_b = tower::service_fn(async |_req: &Request<()>| {
///     Ok::<_, tower::BoxError>(Response::new("b".to_string()))
/// });
///
/// // Both services share the same pool of 50 permits
/// let _service_a = concurrency_layer.layer(service_a);
/// let _service_b = concurrency_layer.layer(service_b);
/// ```
///
/// [HTTP 503]: https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/503
/// [CorsLayer]: apollo_cors::CorsLayer
/// [ErrorLayer]: apollo_errors::tower_http::ErrorLayer
#[derive(Clone)]
pub struct ConcurrencyLimitLayer {
    inner: GlobalConcurrencyLimitLayer,
    counter: LimitCounter,
}

impl ConcurrencyLimitLayer {
    /// Create a concurrency limiting layer.
    ///
    /// The `name` parameter is used to tag concurrency limiting metrics. For limiting incoming
    /// requests from the network, the recommended name is "server". Other limit names are up
    /// to developer discretion.
    ///
    /// The concurrency limit is shared across all services built from this layer. If you need
    /// independent limits for different service stacks, create separate `ConcurrencyLimitLayer`
    /// instances.
    pub fn new(name: &str, limit: NonZeroUsize) -> Self {
        Self {
            inner: GlobalConcurrencyLimitLayer::with_semaphore(Arc::new(Semaphore::new(
                limit.get(),
            ))),
            counter: LimitCounter::new("concurrency", name),
        }
    }
}

impl<S> Layer<S> for ConcurrencyLimitLayer {
    type Service = ConcurrencyLimit<tower::limit::ConcurrencyLimit<S>>;

    fn layer(&self, inner: S) -> Self::Service {
        ConcurrencyLimit::new(self.counter.clone(), self.inner.layer(inner))
    }
}

/// Service that rejects requests when the inner (concurrency-limited) service is not ready.
pub struct ConcurrencyLimit<S> {
    inner: S,
    counter: LimitCounter,
    is_ready: bool,
}

impl<S> ConcurrencyLimit<S> {
    fn new(counter: LimitCounter, inner: S) -> Self {
        Self {
            inner,
            counter,
            is_ready: false,
        }
    }
}

impl<S: Clone> Clone for ConcurrencyLimit<S> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            counter: self.counter.clone(),
            is_ready: false,
        }
    }
}

impl<S, Req> Service<Req> for ConcurrencyLimit<S>
where
    S: Service<Req>,
    S::Error: Into<BoxError>,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = TracedFuture<ResponseFuture<S::Future>>;

    fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        // The inner service will be unready if the concurrency limit is reached. We store that so
        // we can essentially load-shed in our `.call()` implementation.
        self.is_ready = match self.inner.poll_ready(cx) {
            Poll::Pending => false,
            Poll::Ready(Ok(())) => true,
            Poll::Ready(Err(err)) => return Poll::Ready(Err(err.into())),
        };
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let metric_guard = self.counter.request_guard();
        let (response, rejected) = if std::mem::replace(&mut self.is_ready, false) {
            (ResponseFuture::inner(self.inner.call(req)), false)
        } else {
            metric_guard.reject();
            (ResponseFuture::error(QosError::Overloaded.into()), true)
        };
        let exceeded = rejected.then(|| KeyValue::new(EXCEEDED_ATTR, true));
        self.counter
            .instrument(response, SPAN_NAME, ATTR_NAME, exceeded)
    }
}

#[cfg(test)]
mod tests {
    use super::ConcurrencyLimitLayer;
    use apollo_errors::HeapErrorExt as _;
    use apollo_errors::tower_http::ErrorLayer;
    use futures::future::join_all;
    use http::Request;
    use http::Response;
    use http::StatusCode;
    use http_body_util::BodyExt as _;
    use std::num::NonZeroUsize;
    use std::sync::Arc;
    use tokio::sync::Barrier;
    use tokio::sync::Notify;
    use tower::Layer as _;
    use tower::Service as _;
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

        let service =
            ConcurrencyLimitLayer::new("server", NonZeroUsize::new(expected_calls).unwrap())
                .layer(mock_service);

        let responses = join_all(
            (0..expected_calls * 2).map(async |_| service.clone().oneshot(req.clone()).await),
        )
        .await;

        let (successes, errors) = responses
            .into_iter()
            .partition::<Vec<_>, _>(|res| res.is_ok());

        assert_eq!(successes.len(), expected_calls);
        for error in errors {
            let Err(error) = error else {
                unreachable!("we partitioned by is_ok()");
            };
            assert_eq!(error.http_status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(error.to_string(), "Service unavailable");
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

        let service =
            ConcurrencyLimitLayer::new("server", NonZeroUsize::new(expected_calls).unwrap())
                .layer(mock_service);

        let req = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        {
            let responses = join_all(
                (0..expected_calls * 2).map(async |_| service.clone().oneshot(req.clone()).await),
            )
            .await;

            let (successes, errors) = responses
                .into_iter()
                .partition::<Vec<_>, _>(|res| res.is_ok());

            assert_eq!(successes.len(), expected_calls);
            for error in errors {
                let Err(error) = error else {
                    unreachable!("we partitioned by is_ok()");
                };
                assert_eq!(error.http_status(), StatusCode::SERVICE_UNAVAILABLE);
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

        let mut service = ConcurrencyLimitLayer::new("server", NonZeroUsize::new(10).unwrap())
            .layer(mock_service);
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
        let Err(error) = unready.call(Request::new(())).await else {
            panic!("unready service should not be able to return a response");
        };
        assert_eq!(error.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn test_shared_concurrency_limit_across_stacks() {
        let (mock_service, mut handle) = mock::pair();

        let requests_per_stack = 5;
        let limit = 9;

        // Only `limit` requests should reach the inner service,
        // the 10th concurrent request should be rejected.
        let barrier = Arc::new(Barrier::new(limit));
        let handle_task = tokio::spawn(async move {
            for _ in 0..limit {
                let (_request, send_response) =
                    handle.next_request().await.expect("service not called");
                let barrier = barrier.clone();
                tokio::task::spawn(async move {
                    barrier.wait().await;
                    send_response.send_response(ok_response());
                });
            }

            assert!(handle.next_request().await.is_none());
        });

        let layer = ConcurrencyLimitLayer::new("server", NonZeroUsize::new(limit).unwrap());
        let service_a = layer.layer(mock_service.clone());
        let service_b = layer.layer(mock_service);

        let req = Request::get("/")
            .header(http::header::ACCEPT, "application/json")
            .body(())
            .unwrap();

        let responses_a = join_all(
            (0..requests_per_stack).map(async |_| service_a.clone().oneshot(req.clone()).await),
        );
        let responses_b = join_all(
            (0..requests_per_stack).map(async |_| service_b.clone().oneshot(req.clone()).await),
        );

        let (responses_a, responses_b) = tokio::join!(responses_a, responses_b);
        let all_responses: Vec<_> = responses_a.into_iter().chain(responses_b).collect();

        let (successes, errors) = all_responses
            .into_iter()
            .partition::<Vec<_>, _>(|res| res.is_ok());

        assert_eq!(successes.len(), limit);
        for error in errors {
            let Err(error) = error else {
                unreachable!("we partitioned by is_ok()");
            };
            assert_eq!(error.http_status(), StatusCode::SERVICE_UNAVAILABLE);
        }

        drop(service_a);
        drop(service_b);

        handle_task.await.unwrap();
    }

    #[tokio::test]
    async fn accepted_request_emits_concurrency_limit_span() {
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let service =
            tower::service_fn(async |_req: Request<()>| Ok::<_, tower::BoxError>(ok_response()));
        let service =
            ConcurrencyLimitLayer::new("server", NonZeroUsize::new(1).unwrap()).layer(service);

        let res = service
            .oneshot(Request::get("/").body(()).unwrap())
            .await
            .expect("under-limit request should succeed");
        assert_eq!(res.status(), StatusCode::OK);

        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.concurrency_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.concurrency_limit.name: server
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.platform.qos.limits.requests
          description: The number of requests processed by rate limiting layer
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  limit.kind: concurrency
                  limit.name: server
                  limit.status: accepted
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn rejected_request_emits_concurrency_limit_span() {
        let ctx = apollo_opentelemetry_test::TelemetryContext::new();

        let (mock_service, mut handle) = mock::pair::<Request<()>, Response<&'static str>>();
        let notify = Arc::new(Notify::new());
        let waiter = notify.clone();
        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            waiter.notified().await;
            send_response.send_response(
                Response::builder()
                    .status(StatusCode::OK)
                    .body("ok")
                    .unwrap(),
            );
        });

        let service =
            ConcurrencyLimitLayer::new("server", NonZeroUsize::new(1).unwrap()).layer(mock_service);

        // Hold the single permit on a long-running call so the second is rejected.
        let mut readied = service.clone().ready_oneshot().await.unwrap();
        let in_flight = readied.call(Request::get("/").body(()).unwrap());

        let err = service
            .clone()
            .oneshot(Request::get("/").body(()).unwrap())
            .await
            .expect_err("second request should be rejected");
        assert_eq!(err.http_status(), StatusCode::SERVICE_UNAVAILABLE);

        notify.notify_one();
        in_flight.await.unwrap();
        drop(service);
        handle_task.await.unwrap();

        // Both requests emit a span; the rejected one additionally carries exceeded=true.
        apollo_opentelemetry_test::assert_spans_snapshot!(ctx, @r#"
        - name: apollo.qos.concurrency_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.concurrency_limit.exceeded: "true"
            apollo.qos.concurrency_limit.name: server
        - name: apollo.qos.concurrency_limit
          span_kind: Internal
          is_sampled: true
          attributes:
            apollo.qos.concurrency_limit.name: server
        "#);
        apollo_opentelemetry_test::assert_metrics_snapshot!(ctx, @r#"
        - name: apollo.platform.qos.limits.requests
          description: The number of requests processed by rate limiting layer
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  limit.kind: concurrency
                  limit.name: server
                  limit.status: accepted
                value: 1
              - attributes:
                  limit.kind: concurrency
                  limit.name: server
                  limit.status: rejected
                value: 1
            is_monotonic: true
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn test_concurrency_limit_response_shape() {
        let (mock_service, mut handle) = mock::pair();

        let notify = Arc::new(Notify::new());
        let waiter = notify.clone();
        let handle_task = tokio::spawn(async move {
            let (_request, send_response) =
                handle.next_request().await.expect("service not called");
            // Keep this request in flight
            waiter.notified().await;
            send_response.send_response(ok_response());
        });

        let service = ServiceBuilder::new()
            .layer(ErrorLayer::new())
            .layer(ConcurrencyLimitLayer::new(
                "server",
                NonZeroUsize::new(1).unwrap(),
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
        let mut readied = service.clone().ready_oneshot().await.unwrap();
        let limit_consuming_service_call = readied.call(Request::get("/").body(()).unwrap());

        // With ErrorLayer, we should get a formatted response
        let res = service
            .clone()
            .oneshot(json_request.clone())
            .await
            .expect("should return a response");
        assert_eq!(
            res.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "should be unavailable"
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
              "error": "qos::overloaded",
              "message": "Service unavailable"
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
            StatusCode::SERVICE_UNAVAILABLE,
            "should be unavailable"
        );
        let bytes = res
            .into_body()
            .collect()
            .await
            .expect("should receive full body")
            .to_bytes();

        let text = std::str::from_utf8(&bytes).expect("body should be utf-8");
        assert_eq!(text, "[qos::overloaded] Service unavailable");

        // Complete the initial request
        notify.notify_one();
        let res = limit_consuming_service_call
            .await
            .expect("should return a response");
        assert_eq!(res.status(), StatusCode::OK);

        drop(service);

        handle_task.await.unwrap();
    }
}
