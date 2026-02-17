//! Span instrumentation layer and service for tower.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use opentelemetry::trace::{FutureExt as OtelFutureExt, Span, TraceContextExt, WithContext};
use pin_project_lite::pin_project;
use tower::{Layer, Service};

/// A tower [`Layer`] that wraps services with OpenTelemetry span instrumentation.
///
/// The layer takes a closure that creates a span from a request reference.
/// The span will be active for the duration of the inner service's response future.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry::tower::SpanLayer;
/// use apollo_opentelemetry::span;
/// use tower::ServiceBuilder;
///
/// # fn wrap<S>(inner: S) -> impl tower::Service<String>
/// # where S: tower::Service<String> {
/// let layer = SpanLayer::new(|req: &String| {
///     span!("handle-request", "request.len" = req.len() as i64)
/// });
///
/// ServiceBuilder::new()
///     .layer(layer)
///     .service(inner)
/// # }
/// ```
///
/// For a more ergonomic API, see [`ServiceBuilderExt::trace`](super::ServiceBuilderExt::trace).
#[derive(Clone)]
pub struct SpanLayer<F> {
    make_span: F,
}

impl<F> SpanLayer<F> {
    /// Creates a new `SpanLayer` with the given span factory function.
    ///
    /// The function receives a reference to each request and should return a span.
    pub fn new(make_span: F) -> Self {
        Self { make_span }
    }
}

impl<S, F> Layer<S> for SpanLayer<F>
where
    F: Clone,
{
    type Service = SpanService<S, F>;

    fn layer(&self, inner: S) -> Self::Service {
        SpanService {
            inner,
            make_span: self.make_span.clone(),
        }
    }
}

/// A tower [`Service`] that instruments requests with OpenTelemetry spans.
///
/// This is typically created via [`SpanLayer`] rather than constructed directly.
#[derive(Clone)]
pub struct SpanService<S, F> {
    inner: S,
    make_span: F,
}

impl<S, F> SpanService<S, F> {
    /// Creates a new `SpanService` wrapping the given service.
    ///
    /// Prefer using [`SpanLayer`] or [`ServiceBuilderExt::trace`](super::ServiceBuilderExt::trace)
    /// instead of constructing this directly.
    pub fn new(inner: S, make_span: F) -> Self {
        Self { inner, make_span }
    }
}

impl<S, F, Req, Sp> Service<Req> for SpanService<S, F>
where
    S: Service<Req>,
    F: Fn(&Req) -> Sp,
    Sp: Span + Send + Sync + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = SpanFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let span = (self.make_span)(&req);
        let cx = opentelemetry::Context::current_with_span(span);
        // Attach context during the inner call so nested spans see this as parent
        let _guard = cx.clone().attach();
        SpanFuture {
            inner: self.inner.call(req).with_context(cx),
        }
    }
}

pin_project! {
    /// Future returned by [`SpanService`].
    ///
    /// This wraps the inner service's future and ensures the span context
    /// is active during polling.
    pub struct SpanFuture<F> {
        #[pin]
        inner: WithContext<F>,
    }
}

impl<F> Future for SpanFuture<F>
where
    F: Future,
{
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.project().inner.poll(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};

    #[tokio::test]
    async fn test_span_service() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            SpanService::new(inner, |req: &String| {
                crate::span!("echo", "input" = req.as_str())
            })
        });

        assert!(service.poll_ready().is_ready());
        let response = service.call("hello".to_string());
        let (req, send_response) = handle.next_request().await.unwrap();
        assert_eq!(req, "hello");
        send_response.send_response("hello".to_string());
        assert_eq!(response.await.unwrap(), "hello");

        assert_spans_snapshot!(ctx, @r#"
        - name: echo
          span_kind: Internal
          is_sampled: true
          attributes:
            input: hello
        "#);
    }

    #[tokio::test]
    async fn test_span_layer() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            let layer =
                SpanLayer::new(|req: &String| crate::span!("layered", "len" = req.len() as i64));
            layer.layer(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response = service.call("test".to_string());
        let (req, send_response) = handle.next_request().await.unwrap();
        assert_eq!(req, "test");
        send_response.send_response("test".to_string());
        assert_eq!(response.await.unwrap(), "test");

        assert_spans_snapshot!(ctx, @r#"
        - name: layered
          span_kind: Internal
          is_sampled: true
          attributes:
            len: "4"
        "#);
    }
}
