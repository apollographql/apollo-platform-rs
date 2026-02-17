//! Tower middleware for OpenTelemetry context propagation.
//!
//! This module provides tower [`Layer`] and [`Service`] implementations for
//! propagating trace context in HTTP requests.

use std::sync::Arc;

use opentelemetry::propagation::TextMapPropagator;
use opentelemetry::trace::FutureExt as _;
use opentelemetry::trace::WithContext;
use opentelemetry_http::{HeaderExtractor, HeaderInjector};
use tower::{Layer, Service};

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