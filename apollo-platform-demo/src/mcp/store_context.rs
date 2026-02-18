//! Layer to store OpenTelemetry context in request extensions.
//!
//! This is a workaround for frameworks like rmcp that spawn tasks to handle
//! requests, which breaks the task-local OpenTelemetry context propagation.
//!
//! The layer defers the inner service call until poll time, at which point
//! the TracedLayer has already created and attached the span. It then stores
//! `Context::current()` in the request extensions before calling the inner service.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;
use tower::{Layer, Service};

/// Wrapper for OpenTelemetry context stored in request extensions.
///
/// Handlers can retrieve this and attach it to restore the trace context
/// that was lost when the framework spawned a new task.
#[derive(Clone)]
pub struct StoredContext(Arc<opentelemetry::Context>);

impl StoredContext {
    /// Returns a reference to the stored OpenTelemetry context.
    pub fn context(&self) -> &opentelemetry::Context {
        &self.0
    }
}

/// A tower [`Layer`] that stores the current OpenTelemetry context in request extensions.
///
/// This layer defers the inner service call until poll time, ensuring that any
/// spans created by outer layers (like TracedLayer) are included in the stored context.
///
/// # Service Requirements
///
/// **Requires `S: Clone`**, similar to retry middleware.
#[derive(Clone, Copy, Default)]
pub struct StoreContextLayer;

impl StoreContextLayer {
    pub fn new() -> Self {
        Self
    }
}

impl<S> Layer<S> for StoreContextLayer {
    type Service = StoreContextService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        StoreContextService { inner }
    }
}

/// Service that stores context in request extensions at poll time.
#[derive(Clone)]
pub struct StoreContextService<S> {
    inner: S,
}

impl<S, B> Service<http::Request<B>> for StoreContextService<S>
where
    S: Service<http::Request<B>> + Clone,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = StoreContextFuture<S, B>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: http::Request<B>) -> Self::Future {
        // Clone pattern: take the ready service, leave a clone for next request
        let clone = self.inner.clone();
        let service = std::mem::replace(&mut self.inner, clone);

        StoreContextFuture::Pending {
            service: Some(service),
            request: Some(req),
        }
    }
}

pin_project! {
    /// Future that stores context and calls the inner service on first poll.
    #[project = StoreContextFutureProj]
    pub enum StoreContextFuture<S, B>
    where
        S: Service<http::Request<B>>,
    {
        Pending {
            service: Option<S>,
            request: Option<http::Request<B>>,
        },
        Active {
            #[pin]
            future: S::Future,
        },
    }
}

impl<S, B> Future for StoreContextFuture<S, B>
where
    S: Service<http::Request<B>>,
{
    type Output = Result<S::Response, S::Error>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        // On first poll, store the current context and call the inner service
        if let StoreContextFutureProj::Pending { service, request } = self.as_mut().project() {
            let mut svc = service.take().expect("polled after completion");
            let mut req = request.take().expect("polled after completion");

            // Store the current context (which includes spans from outer layers)
            req.extensions_mut()
                .insert(StoredContext(Arc::new(opentelemetry::Context::current())));

            self.set(StoreContextFuture::Active {
                future: svc.call(req),
            });
        }

        // Poll the inner future
        match self.project() {
            StoreContextFutureProj::Active { future } => future.poll(cx),
            StoreContextFutureProj::Pending { .. } => unreachable!(),
        }
    }
}
