//! Span instrumentation layer and service for tower.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use opentelemetry::trace::{SpanBuilder, TraceContextExt, Tracer};
use pin_project_lite::pin_project;
use tower::{Layer, Service};

/// A tower [`Layer`] that wraps services with OpenTelemetry span instrumentation.
///
/// The layer takes a closure that creates a [`SpanBuilder`] from a request reference.
/// The span is started lazily on first poll, ensuring spans are only created when
/// work actually begins.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry::tower::SpanLayer;
/// use opentelemetry::trace::SpanBuilder;
/// use tower::ServiceBuilder;
///
/// # fn wrap<S>(inner: S) -> impl tower::Service<String>
/// # where S: tower::Service<String> {
/// let layer = SpanLayer::new(|req: &String| {
///     SpanBuilder::from_name("handle-request")
/// });
///
/// ServiceBuilder::new()
///     .layer(layer)
///     .service(inner)
/// # }
/// ```
///
/// For a more ergonomic API, see [`ServiceBuilderExt::traced`](super::ServiceBuilderExt::traced).
#[derive(Clone)]
pub struct SpanLayer<F> {
    make_span: F,
}

impl<F> SpanLayer<F> {
    /// Creates a new `SpanLayer` with the given span builder factory function.
    ///
    /// The function receives a reference to each request and should return a
    /// [`SpanBuilder`]. The span will be started lazily on first poll.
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
    /// Prefer using [`SpanLayer`] or [`ServiceBuilderExt::traced`](super::ServiceBuilderExt::traced)
    /// instead of constructing this directly.
    pub fn new(inner: S, make_span: F) -> Self {
        Self { inner, make_span }
    }
}

impl<S, F, Req> Service<Req> for SpanService<S, F>
where
    S: Service<Req>,
    F: Fn(&Req) -> SpanBuilder,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = SpanFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let builder = (self.make_span)(&req);
        SpanFuture {
            inner: self.inner.call(req),
            state: SpanState::Pending(Box::new(builder)),
        }
    }
}

/// State for lazy span creation in [`SpanFuture`].
enum SpanState {
    /// Span has not been started yet.
    Pending(Box<SpanBuilder>),
    /// Span is active.
    Active(opentelemetry::Context),
}

pin_project! {
    /// Future returned by [`SpanService`].
    ///
    /// The span is created lazily on first poll, ensuring spans are only
    /// started when work actually begins.
    pub struct SpanFuture<F> {
        #[pin]
        inner: F,
        state: SpanState,
    }
}

impl<F> Future for SpanFuture<F>
where
    F: Future,
{
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // Start the span on first poll, capturing current context as parent
        let span_cx = match this.state {
            SpanState::Pending(builder) => {
                // Take ownership of builder by replacing with a dummy
                let builder = std::mem::replace(builder, Box::new(SpanBuilder::from_name("")));
                let parent_cx = opentelemetry::Context::current();
                let tracer = opentelemetry::global::tracer(env!("CARGO_PKG_NAME"));
                let span = tracer.build_with_context(*builder, &parent_cx);
                let span_cx = parent_cx.with_span(span);
                *this.state = SpanState::Active(span_cx.clone());
                span_cx
            }
            SpanState::Active(cx) => cx.clone(),
        };

        // Poll with span context active
        let _guard = span_cx.attach();
        this.inner.poll(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
    use opentelemetry::KeyValue;

    #[tokio::test]
    async fn test_span_service() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            SpanService::new(inner, |req: &String| {
                SpanBuilder::from_name("echo")
                    .with_attributes([KeyValue::new("input", req.clone())])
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
            let layer = SpanLayer::new(|req: &String| {
                SpanBuilder::from_name("layered")
                    .with_attributes([KeyValue::new("len", req.len() as i64)])
            });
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
