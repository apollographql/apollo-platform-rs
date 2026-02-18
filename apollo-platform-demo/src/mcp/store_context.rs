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

#[cfg(test)]
mod tests {
    use super::*;
    use http::Request;
    use opentelemetry::trace::TraceContextExt;
    use std::convert::Infallible;
    use std::future::Ready;
    use tower::ServiceExt;

    /// Mock service that captures the request and returns it for inspection.
    #[derive(Clone)]
    struct CaptureService;

    impl Service<Request<()>> for CaptureService {
        type Response = Request<()>;
        type Error = Infallible;
        type Future = Ready<Result<Self::Response, Self::Error>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, req: Request<()>) -> Self::Future {
            std::future::ready(Ok(req))
        }
    }

    #[tokio::test]
    async fn stores_context_in_request_extensions() {
        let service = StoreContextLayer::new().layer(CaptureService);
        let request = Request::builder().uri("/test").body(()).unwrap();

        let response = service.oneshot(request).await.unwrap();

        // Verify StoredContext was added to extensions
        let stored = response.extensions().get::<StoredContext>();
        assert!(stored.is_some(), "StoredContext should be in extensions");
    }

    #[tokio::test]
    async fn stored_context_contains_current_span() {
        use apollo_opentelemetry::span;

        let service = StoreContextLayer::new().layer(CaptureService);

        // Create a parent span and verify it's captured
        let response = span!("test-parent", async {
            let request = Request::builder().uri("/test").body(()).unwrap();
            service.oneshot(request).await.unwrap()
        })
        .await;

        let stored = response.extensions().get::<StoredContext>().unwrap();
        let span = stored.context().span();
        let span_cx = span.span_context();

        // The stored context should have a valid span from the parent
        assert!(span_cx.is_valid(), "stored context should have valid span");
    }
}
