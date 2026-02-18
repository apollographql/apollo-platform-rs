//! Traced layer and service for tower.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use opentelemetry::InstrumentationScope;
use opentelemetry::global::BoxedTracer;
use opentelemetry::trace::{SpanBuilder, TraceContextExt, Tracer, TracerProvider};
use pin_project_lite::pin_project;
use tower::{Layer, Service};

/// A tower [`Layer`] that wraps services with OpenTelemetry span instrumentation.
///
/// The layer takes an [`InstrumentationScope`] and a closure that creates a [`SpanBuilder`]
/// from a request reference. The span is started lazily on first poll, ensuring spans are
/// only created when work actually begins.
///
/// The tracer is resolved once when the layer is created and cached, avoiding repeated
/// lookups on every request.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry::{default_instrumentation_scope, tower::TracedLayer};
/// use opentelemetry::trace::SpanBuilder;
/// use tower::ServiceBuilder;
///
/// # fn wrap<S>(inner: S) -> impl tower::Service<String>
/// # where S: tower::Service<String> {
/// let layer = TracedLayer::new(default_instrumentation_scope!(), |req: &String| {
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
pub struct TracedLayer<F> {
    tracer: Arc<BoxedTracer>,
    make_span: F,
}

impl<F> TracedLayer<F> {
    /// Creates a new `TracedLayer` with the given scope and span builder factory function.
    ///
    /// The tracer is resolved immediately from the global tracer provider and cached.
    /// The function receives a reference to each request and should return a
    /// [`SpanBuilder`]. The span will be started lazily on first poll.
    pub fn new(scope: &'static InstrumentationScope, make_span: F) -> Self {
        let tracer = opentelemetry::global::tracer_provider().tracer_with_scope(scope.clone());
        Self {
            tracer: Arc::new(tracer),
            make_span,
        }
    }
}

impl<S, F> Layer<S> for TracedLayer<F>
where
    F: Clone,
{
    type Service = TracedService<S, F>;

    fn layer(&self, inner: S) -> Self::Service {
        TracedService {
            inner,
            tracer: Arc::clone(&self.tracer),
            make_span: self.make_span.clone(),
        }
    }
}

/// A tower [`Service`] that instruments requests with OpenTelemetry spans.
///
/// This is typically created via [`TracedLayer`] rather than constructed directly.
#[derive(Clone)]
pub struct TracedService<S, F> {
    inner: S,
    tracer: Arc<BoxedTracer>,
    make_span: F,
}

impl<S, F> TracedService<S, F> {
    /// Creates a new `TracedService` wrapping the given service.
    ///
    /// The tracer is resolved immediately from the global tracer provider and cached.
    /// Prefer using [`TracedLayer`] or [`ServiceBuilderExt::traced`](super::ServiceBuilderExt::traced)
    /// instead of constructing this directly.
    pub fn new(inner: S, scope: &'static InstrumentationScope, make_span: F) -> Self {
        let tracer = opentelemetry::global::tracer_provider().tracer_with_scope(scope.clone());
        Self {
            inner,
            tracer: Arc::new(tracer),
            make_span,
        }
    }
}

impl<S, F, Req> Service<Req> for TracedService<S, F>
where
    S: Service<Req>,
    F: Fn(&Req) -> SpanBuilder,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = TracedFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let builder = (self.make_span)(&req);
        TracedFuture {
            inner: self.inner.call(req),
            state: SpanState::Pending {
                tracer: Arc::clone(&self.tracer),
                builder: Box::new(builder),
            },
        }
    }
}

/// State for lazy span creation in [`TracedFuture`].
enum SpanState {
    /// Span has not been started yet.
    Pending {
        tracer: Arc<BoxedTracer>,
        builder: Box<SpanBuilder>,
    },
    /// Span is active.
    Active(opentelemetry::Context),
}

pin_project! {
    /// Future returned by [`TracedService`].
    ///
    /// The span is created lazily on first poll, ensuring spans are only
    /// started when work actually begins.
    pub struct TracedFuture<F> {
        #[pin]
        inner: F,
        state: SpanState,
    }
}

impl<F> Future for TracedFuture<F>
where
    F: Future,
{
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // Start the span on first poll, capturing current context as parent
        let span_cx = match this.state {
            SpanState::Pending { tracer, builder } => {
                // Take ownership of builder by replacing with a dummy
                let builder = std::mem::replace(builder, Box::new(SpanBuilder::from_name("")));
                let parent_cx = opentelemetry::Context::current();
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

    fn test_scope() -> &'static InstrumentationScope {
        static SCOPE: std::sync::LazyLock<InstrumentationScope> =
            std::sync::LazyLock::new(|| InstrumentationScope::builder("test").build());
        &SCOPE
    }

    #[tokio::test]
    async fn test_traced_service() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            TracedService::new(inner, test_scope(), |req: &String| {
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
    async fn test_traced_layer() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            let layer = TracedLayer::new(test_scope(), |req: &String| {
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
