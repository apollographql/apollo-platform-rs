//! Tower middleware for OpenTelemetry instrumentation.
//!
//! This module provides tower [`Layer`](tower::Layer) and [`Service`](tower::Service)
//! implementations for instrumenting requests with OpenTelemetry spans.
//!
//! # Example
//!
//! ```
//! use apollo_opentelemetry::tower::ServiceBuilderExt;
//! use apollo_opentelemetry::span;
//! use tower::ServiceBuilder;
//!
//! # fn wrap<S>(inner: S) -> impl tower::Service<String>
//! # where S: tower::Service<String> {
//! ServiceBuilder::new()
//!     .with_span(|req: &String| {
//!         span!("handle-request", "request.len" = req.len() as i64)
//!     })
//!     .service(inner)
//! # }
//! ```

mod span;

pub use span::{SpanFuture, SpanLayer, SpanService};

use opentelemetry::trace::Span;
use tower::ServiceBuilder;

/// Extension trait for [`ServiceBuilder`] to add OpenTelemetry instrumentation.
pub trait ServiceBuilderExt<L> {
    /// Adds a span layer that creates spans from requests.
    ///
    /// The provided function receives a reference to each request and should
    /// return a span. The span will be active for the duration of the inner
    /// service's response future.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_opentelemetry::tower::ServiceBuilderExt;
    /// use apollo_opentelemetry::span;
    /// use tower::ServiceBuilder;
    ///
    /// # fn wrap<S>(inner: S) -> impl tower::Service<String>
    /// # where S: tower::Service<String> {
    /// ServiceBuilder::new()
    ///     .with_span(|req: &String| {
    ///         span!("process", "request.len" = req.len() as i64)
    ///     })
    ///     .service(inner)
    /// # }
    /// ```
    fn with_span<F, Req, Sp>(
        self,
        make_span: F,
    ) -> ServiceBuilder<tower::layer::util::Stack<SpanLayer<F>, L>>
    where
        F: Fn(&Req) -> Sp + Clone,
        Sp: Span + Send + Sync + 'static;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn with_span<F, Req, Sp>(
        self,
        make_span: F,
    ) -> ServiceBuilder<tower::layer::util::Stack<SpanLayer<F>, L>>
    where
        F: Fn(&Req) -> Sp + Clone,
        Sp: Span + Send + Sync + 'static,
    {
        self.layer(SpanLayer::new(make_span))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};

    #[tokio::test]
    async fn test_service_builder_ext() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .with_span(|req: &String| crate::span!("echo", "input" = req.as_str()))
                .service(inner)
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
}
