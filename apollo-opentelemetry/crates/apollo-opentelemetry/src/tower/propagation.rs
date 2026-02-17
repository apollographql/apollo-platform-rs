//! Tower middleware for OpenTelemetry context propagation.
//!
//! This module provides tower [`Layer`] and [`Service`] implementations for
//! propagating trace context in HTTP requests.

use std::sync::Arc;

use opentelemetry::propagation::{TextMapCompositePropagator, TextMapPropagator};
use opentelemetry::trace::FutureExt as _;
use opentelemetry::trace::WithContext;
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_http::{HeaderExtractor, HeaderInjector};
use opentelemetry_sdk::propagation::{BaggagePropagator, TraceContextPropagator};
use tower::{Layer, Service};

pub use crate::config::propagator::{Propagator, PropagatorConfig};

impl From<&PropagatorConfig> for TextMapCompositePropagator {
    fn from(config: &PropagatorConfig) -> Self {
        TextMapCompositePropagator::new(
            config
                .composite
                .iter()
                .map(|prop| -> Box<dyn TextMapPropagator + Send + Sync> {
                    match prop {
                        Propagator::Tracecontext => Box::new(TraceContextPropagator::new()),
                        Propagator::Baggage => Box::new(BaggagePropagator::new()),
                        Propagator::Xray => Box::new(XrayPropagator::new()),
                        _ => unimplemented!("{prop:?}"),
                    }
                })
                .collect(),
        )
    }
}

impl From<PropagatorConfig> for TextMapCompositePropagator {
    fn from(config: PropagatorConfig) -> Self {
        TextMapCompositePropagator::from(&config)
    }
}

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
/// into request headers before sending.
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

        let fut = {
            let _guard = cx.clone().attach();
            self.inner.call(req)
        };

        fut.with_context(cx)
    }
}

/// A tower [`Service`] that injects trace context into outgoing HTTP requests.
///
/// This service injects the current OpenTelemetry trace context into request
/// headers before forwarding to the inner service. This enables distributed
/// tracing across service boundaries.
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
    S: Service<http::Request<B>>,
{
    type Error = S::Error;
    type Response = S::Response;
    type Future = S::Future;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut req: http::Request<B>) -> Self::Future {
        let propagator = &*self.propagator;
        propagator.inject(&mut HeaderInjector(req.headers_mut()));

        self.inner.call(req)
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
        use opentelemetry::trace::{Tracer, TraceContextExt};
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
}