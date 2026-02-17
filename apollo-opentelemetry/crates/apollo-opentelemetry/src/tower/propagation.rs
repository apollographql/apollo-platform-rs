//! Tower middleware for OpenTelemetry context propagation.
//!
//! This module provides tower [`Layer`] and [`Service`] implementations for
//! propagating trace context in HTTP requests.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use opentelemetry::propagation::TextMapPropagator;
use opentelemetry::trace::FutureExt as _;
use opentelemetry::trace::WithContext;
use opentelemetry_http::{HeaderExtractor, HeaderInjector};
use pin_project_lite::pin_project;
use tower::{Layer, Service};

pub use crate::config::propagator::{Propagator, PropagatorConfig};

/// A tower [`Layer`] that extracts trace context from incoming HTTP requests.
///
/// This layer wraps services to extract OpenTelemetry trace context from
/// request headers and set it as the current context for the duration of
/// the request.
#[derive(Debug, Clone)]
pub struct HttpServerPropagatorLayer {
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl HttpServerPropagatorLayer {
    /// Creates a new `HttpServerPropagatorLayer` with the given propagator.
    pub fn new(propagator: impl TextMapPropagator + Send + Sync + 'static) -> Self {
        Self {
            propagator: Arc::new(propagator),
        }
    }
}

impl<S> Layer<S> for HttpServerPropagatorLayer {
    type Service = HttpServerPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpServerPropagator::new(inner, self.propagator.clone())
    }
}

/// A tower [`Layer`] that injects trace context into outgoing HTTP requests.
///
/// This layer wraps services to inject the current OpenTelemetry trace context
/// into request headers (e.g., `traceparent`) before sending. This enables
/// distributed tracing across service boundaries.
///
/// # Layer Ordering
///
/// Place this layer **inside** any tracing layers so the trace context includes
/// spans created by outer layers:
///
/// ```text
/// ServiceBuilder::new()
///     .traced(...)              // Creates span (outer)
///     .http_client_propagation(...) // Injects span context (inner)
///     .service(http_client)
/// ```
///
/// Context injection happens lazily on first poll, so even spans created lazily
/// by outer layers will be included in the propagated headers.
///
/// # Service Requirements
///
/// The wrapped service must implement `Clone`. This is the same requirement as
/// [`tower::retry::Retry`] and other middleware that may call the inner service
/// multiple times or defer the call.
#[derive(Debug, Clone)]
pub struct HttpClientPropagatorLayer {
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl HttpClientPropagatorLayer {
    /// Creates a new `HttpClientPropagatorLayer` with the given propagator.
    pub fn new(propagator: impl TextMapPropagator + Send + Sync + 'static) -> Self {
        Self {
            propagator: Arc::new(propagator),
        }
    }
}

impl<S> Layer<S> for HttpClientPropagatorLayer {
    type Service = HttpClientPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpClientPropagator::new(inner, self.propagator.clone())
    }
}

/// A tower [`Service`] that extracts trace context from incoming HTTP requests.
///
/// This service extracts OpenTelemetry trace context from request headers and
/// sets it as the current context. The inner service's future runs with this
/// context active, allowing child spans to be linked to the incoming trace.
///
/// Created via [`HttpServerPropagatorLayer`].
#[derive(Clone)]
pub struct HttpServerPropagator<S> {
    inner: S,
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl<S> HttpServerPropagator<S> {
    fn new(inner: S, propagator: Arc<dyn TextMapPropagator + Send + Sync>) -> Self {
        Self { inner, propagator }
    }
}

impl<B, S> Service<http::Request<B>> for HttpServerPropagator<S>
where
    S: Service<http::Request<B>>,
{
    type Error = S::Error;
    type Response = S::Response;
    type Future = WithContext<S::Future>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: http::Request<B>) -> Self::Future {
        let propagator = &*self.propagator;
        let cx = propagator.extract(&HeaderExtractor(req.headers()));

        // Don't attach context during call() - only set it up for the future.
        // This ensures spans are created with the extracted context only when
        // the future is polled, matching the expectation that work (and span
        // creation) happens during polling, not during call().
        self.inner.call(req).with_context(cx)
    }
}

/// A tower [`Service`] that injects trace context into outgoing HTTP requests.
///
/// Injects the current OpenTelemetry trace context (e.g., `traceparent` header)
/// into outgoing requests for distributed tracing.
///
/// # Lazy Context Injection
///
/// Context is injected **on first poll**, not when `call()` is invoked. This
/// ensures that spans created lazily by outer middleware layers are included
/// in the propagated trace context.
///
/// For example, with this layer stack:
/// ```text
/// SpanLayer -> HttpClientPropagator -> HttpClient
/// ```
///
/// The `SpanLayer` creates its span on first poll. Because `HttpClientPropagator`
/// also waits until first poll to inject headers, the span context will include
/// the `SpanLayer`'s span as the parent.
///
/// # Service Requirements
///
/// **Requires `S: Clone`**, same as [`tower::retry::Retry`].
///
/// Created via [`HttpClientPropagatorLayer`].
#[derive(Clone)]
pub struct HttpClientPropagator<S> {
    inner: S,
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl<S> HttpClientPropagator<S> {
    fn new(inner: S, propagator: Arc<dyn TextMapPropagator + Send + Sync>) -> Self {
        Self { inner, propagator }
    }
}

impl<B, S> Service<http::Request<B>> for HttpClientPropagator<S>
where
    S: Service<http::Request<B>> + Clone,
{
    type Error = S::Error;
    type Response = S::Response;
    type Future = HttpClientPropagatorFuture<S, B>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: http::Request<B>) -> Self::Future {
        // Take the ready service via mem::replace, leaving a clone for subsequent
        // requests. This ensures the service that poll_ready was called on is the
        // one that handles this request (standard tower pattern, same as Retry).
        //
        // Note: The inner service.call() is deferred until first poll (for lazy
        // context injection). This means there's a window where the service's
        // readiness could theoretically change, but this is fine for HTTP clients
        // where futures are typically polled immediately.
        let clone = self.inner.clone();
        let service = std::mem::replace(&mut self.inner, clone);
        HttpClientPropagatorFuture::Pending {
            service: Some(service),
            request: Some(req),
            propagator: self.propagator.clone(),
        }
    }
}

pin_project! {
    /// Future returned by [`HttpClientPropagator`].
    ///
    /// On first poll, injects the current trace context into request headers
    /// and calls the inner service. Subsequent polls forward to the inner future.
    #[project = HttpClientPropagatorFutureProj]
    pub enum HttpClientPropagatorFuture<S, B>
    where
        S: Service<http::Request<B>>,
    {
        Pending {
            service: Option<S>,
            request: Option<http::Request<B>>,
            propagator: Arc<dyn TextMapPropagator + Send + Sync>,
        },
        Active {
            #[pin]
            future: S::Future,
        },
    }
}

impl<S, B> std::future::Future for HttpClientPropagatorFuture<S, B>
where
    S: Service<http::Request<B>>,
{
    type Output = Result<S::Response, S::Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        // Handle state transition from Pending to Active
        if let HttpClientPropagatorFutureProj::Pending {
            service,
            request,
            propagator,
        } = self.as_mut().project()
        {
            let mut svc = service.take().expect("polled after completion");
            let mut req = request.take().expect("polled after completion");
            propagator.inject(&mut HeaderInjector(req.headers_mut()));

            self.set(HttpClientPropagatorFuture::Active {
                future: svc.call(req),
            });
        }

        // Project and poll the active future
        match self.project() {
            HttpClientPropagatorFutureProj::Active { future } => future.poll(cx),
            HttpClientPropagatorFutureProj::Pending { .. } => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tower::ServiceBuilderExt;
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
    use http::{Request, Response};
    use opentelemetry::trace::SpanBuilder;
    use opentelemetry_sdk::propagation::TraceContextPropagator;
    use tower::ServiceBuilder;
    use tower::ServiceExt as _;

    #[tokio::test]
    async fn test_server_propagator_extracts_parent_context() {
        let ctx = TelemetryContext::new();

        // Create a service that extracts trace context and creates a child span
        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .layer(HttpServerPropagatorLayer::new(TraceContextPropagator::new()))
                .traced(|_req: &Request<()>| {
                    SpanBuilder::from_name("server-span")
                        .with_kind(opentelemetry::trace::SpanKind::Server)
                })
                .service(inner)
        });

        // Build request with traceparent header
        let traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let req = Request::builder()
            .header("traceparent", traceparent)
            .body(())
            .unwrap();

        assert!(service.poll_ready().is_ready());
        let response_fut = service.call(req);

        let (_req, send_response) = handle.next_request().await.unwrap();
        send_response.send_response(Response::new("ok"));
        response_fut.await.unwrap();

        // The span should have the propagated trace as its parent
        assert_spans_snapshot!(ctx, @r#"
        - name: server-span
          span_kind: Server
          has_parent: true
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_server_propagator_context_only_active_during_poll() {
        // This test verifies that the extracted context is only active during
        // future polling, not during call(). Spans created in call() should NOT
        // have the extracted context as parent.

        use opentelemetry::trace::Tracer;
        use std::future::Future;
        use std::pin::Pin;
        use std::task::{Context, Poll};

        let ctx = TelemetryContext::new();

        // A service that creates spans both in call() and during poll()
        #[derive(Clone)]
        struct SpanInCallAndPoll;

        impl Service<Request<()>> for SpanInCallAndPoll {
            type Response = Response<&'static str>;
            type Error = std::convert::Infallible;
            type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

            fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
                Poll::Ready(Ok(()))
            }

            fn call(&mut self, _req: Request<()>) -> Self::Future {
                // Create a span in call() - this should NOT have the extracted parent
                let tracer = opentelemetry::global::tracer("test");
                let _span = tracer.start("span-in-call");

                Box::pin(async {
                    // Create a span during poll - this SHOULD have the extracted parent
                    let tracer = opentelemetry::global::tracer("test");
                    let _span = tracer.start("span-in-poll");
                    Ok(Response::new("ok"))
                })
            }
        }

        let mut service = ServiceBuilder::new()
            .layer(HttpServerPropagatorLayer::new(TraceContextPropagator::new()))
            .service(SpanInCallAndPoll);

        let traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let req = Request::builder()
            .header("traceparent", traceparent)
            .body(())
            .unwrap();

        service.ready().await.unwrap();
        service.call(req).await.unwrap();

        // span-in-call should NOT have a parent (created outside extracted context)
        // span-in-poll should have a parent (created within extracted context)
        assert_spans_snapshot!(ctx, @r#"
        - name: span-in-call
          span_kind: Internal
          is_sampled: true
        - name: span-in-poll
          span_kind: Internal
          has_parent: true
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_client_propagator_injects_context() {
        let ctx = TelemetryContext::new();

        let propagator = TraceContextPropagator::new();

        // Create a service that captures the request headers
        let captured_headers = std::sync::Arc::new(std::sync::Mutex::new(None));
        let captured_clone = captured_headers.clone();

        let service = tower::service_fn(move |req: Request<()>| {
            let traceparent = req
                .headers()
                .get("traceparent")
                .map(|v| v.to_str().unwrap().to_string());
            *captured_clone.lock().unwrap() = traceparent;
            async { Ok::<_, std::convert::Infallible>(Response::new("ok")) }
        });

        let mut service = ServiceBuilder::new()
            .layer(HttpClientPropagatorLayer::new(propagator))
            .service(service);

        // Create a span and make the request within that span's context
        // so the propagator has something to inject
        use opentelemetry::trace::{TraceContextExt, Tracer};
        let tracer = opentelemetry::global::tracer("test");
        let span = tracer.start("client-span");
        let cx = opentelemetry::Context::current_with_span(span);
        let _guard = cx.attach();

        let req = Request::builder().body(()).unwrap();
        service.ready().await.unwrap();
        service.call(req).await.unwrap();

        // Verify traceparent header was injected
        let headers = captured_headers.lock().unwrap();
        assert!(
            headers.is_some(),
            "traceparent header should be injected into outgoing request"
        );
        let traceparent = headers.as_ref().unwrap();
        assert!(
            traceparent.starts_with("00-"),
            "traceparent should be in W3C format: {traceparent}"
        );

        // Clean up context
        drop(_guard);

        assert_spans_snapshot!(ctx, @r#"
        - name: client-span
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_server_and_client_propagation_roundtrip() {
        let ctx = TelemetryContext::new();

        let propagator = TraceContextPropagator::new();

        // Capture the traceparent from the "subrequest"
        let captured_traceparent = std::sync::Arc::new(std::sync::Mutex::new(None));
        let captured_clone = captured_traceparent.clone();

        // Inner service that captures headers
        let subrequest_service = tower::service_fn(move |req: Request<()>| {
            let traceparent = req
                .headers()
                .get("traceparent")
                .map(|v| v.to_str().unwrap().to_string());
            *captured_clone.lock().unwrap() = traceparent;
            async { Ok::<_, std::convert::Infallible>(Response::new("subrequest-response")) }
        });

        // Wrap with client propagator
        let subrequest_service = ServiceBuilder::new()
            .layer(HttpClientPropagatorLayer::new(propagator.clone()))
            .service(subrequest_service);

        // Service that makes a subrequest
        let subrequest_service = std::sync::Arc::new(tokio::sync::Mutex::new(subrequest_service));
        let make_subrequest = tower::service_fn(move |_req: Request<()>| {
            let svc = subrequest_service.clone();
            async move {
                let subreq = Request::builder().body(()).unwrap();
                let mut guard = svc.lock().await;
                guard.ready().await.unwrap();
                guard.call(subreq).await.unwrap();
                Ok::<_, std::convert::Infallible>(Response::new("ok"))
            }
        });

        // Full server pipeline: extract context -> create span -> make subrequest
        let mut service = ServiceBuilder::new()
            .layer(HttpServerPropagatorLayer::new(propagator))
            .traced(|_req: &Request<()>| {
                SpanBuilder::from_name("handle-request")
                    .with_kind(opentelemetry::trace::SpanKind::Server)
            })
            .service(make_subrequest);

        // Incoming request with trace context
        let incoming_traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let req = Request::builder()
            .header("traceparent", incoming_traceparent)
            .body(())
            .unwrap();

        service.ready().await.unwrap();
        service.call(req).await.unwrap();

        // Verify the subrequest got the propagated trace ID
        let outgoing_traceparent = captured_traceparent.lock().unwrap();
        assert!(
            outgoing_traceparent.is_some(),
            "subrequest should have traceparent header"
        );
        let outgoing = outgoing_traceparent.as_ref().unwrap();
        // Extract trace ID (second segment of traceparent)
        let incoming_trace_id = incoming_traceparent.split('-').nth(1).unwrap();
        let outgoing_trace_id = outgoing.split('-').nth(1).unwrap();
        assert_eq!(
            incoming_trace_id, outgoing_trace_id,
            "trace ID should be propagated through the service"
        );

        assert_spans_snapshot!(ctx, @r#"
        - name: handle-request
          span_kind: Server
          has_parent: true
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_client_propagator_captures_lazy_span_context() {
        // This test verifies that spans created lazily (on first poll) by outer
        // layers are included in the propagated context. This only works because
        // we inject context on first poll, not in call().

        let _ctx = TelemetryContext::new();
        let propagator = TraceContextPropagator::new();

        // Capture the traceparent header
        let captured_traceparent = std::sync::Arc::new(std::sync::Mutex::new(None));
        let captured_clone = captured_traceparent.clone();

        let inner = tower::service_fn(move |req: Request<()>| {
            let traceparent = req
                .headers()
                .get("traceparent")
                .map(|v| v.to_str().unwrap().to_string());
            *captured_clone.lock().unwrap() = traceparent;
            async { Ok::<_, std::convert::Infallible>(Response::new("ok")) }
        });

        // Stack: SpanLayer (lazy) -> HttpClientPropagatorLayer -> inner
        // The span is created on first poll, AFTER call() returns.
        // If we injected in call(), the span wouldn't be in the context yet.
        let mut service = ServiceBuilder::new()
            .traced(|_req: &Request<()>| {
                SpanBuilder::from_name("lazy-client-span")
                    .with_kind(opentelemetry::trace::SpanKind::Client)
            })
            .layer(HttpClientPropagatorLayer::new(propagator))
            .service(inner);

        let req = Request::builder().body(()).unwrap();
        service.ready().await.unwrap();
        service.call(req).await.unwrap();

        // The traceparent should be present (proving injection happened)
        let traceparent = captured_traceparent.lock().unwrap();
        assert!(
            traceparent.is_some(),
            "traceparent should be injected even with lazy span creation"
        );

        // The traceparent should contain a valid span ID (not zeros),
        // proving the lazy span was active when we injected
        let tp = traceparent.as_ref().unwrap();
        let parent_id = tp.split('-').nth(2).unwrap();
        assert_ne!(
            parent_id, "0000000000000000",
            "parent span ID should not be empty - lazy span should be captured"
        );
    }
}
