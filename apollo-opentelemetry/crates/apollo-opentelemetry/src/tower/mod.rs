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
//!     .trace(|req: &String| {
//!         span!("handle-request", "request.len" = req.len() as i64)
//!     })
//!     .service(inner)
//! # }
//! ```

mod record_result;
mod span;

pub use record_result::{RecordResultFuture, RecordResultLayer, RecordResultService};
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
    ///     .trace(|req: &String| {
    ///         span!("process", "request.len" = req.len() as i64)
    ///     })
    ///     .service(inner)
    /// # }
    /// ```
    fn trace<F, Req, Sp>(
        self,
        make_span: F,
    ) -> ServiceBuilder<tower::layer::util::Stack<SpanLayer<F>, L>>
    where
        F: Fn(&Req) -> Sp + Clone,
        Sp: Span + Send + Sync + 'static;

    /// Adds a layer that records the service result to the current span.
    ///
    /// This should be placed after [`trace`](Self::trace) so the result
    /// is recorded before the span ends.
    ///
    /// When the service returns:
    /// - `Ok(_)` → span status set to `Ok`
    /// - `Err(e)` → span status set to `Error` with the error's display message
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_opentelemetry::tower::ServiceBuilderExt;
    /// use apollo_opentelemetry::span;
    /// use tower::ServiceBuilder;
    ///
    /// # fn wrap<S, E: std::fmt::Display>(inner: S) -> impl tower::Service<String, Response = String, Error = E>
    /// # where S: tower::Service<String, Response = String, Error = E> {
    /// ServiceBuilder::new()
    ///     .trace(|req: &String| span!("process"))
    ///     .record_result()
    ///     .service(inner)
    /// # }
    /// ```
    fn record_result(self) -> ServiceBuilder<tower::layer::util::Stack<RecordResultLayer, L>>;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn trace<F, Req, Sp>(
        self,
        make_span: F,
    ) -> ServiceBuilder<tower::layer::util::Stack<SpanLayer<F>, L>>
    where
        F: Fn(&Req) -> Sp + Clone,
        Sp: Span + Send + Sync + 'static,
    {
        self.layer(SpanLayer::new(make_span))
    }

    fn record_result(self) -> ServiceBuilder<tower::layer::util::Stack<RecordResultLayer, L>> {
        self.layer(RecordResultLayer::new())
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
                .trace(|req: &String| crate::span!("echo", "input" = req.as_str()))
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

    #[tokio::test]
    async fn test_service_builder_ext_with_record_result() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .trace(|req: &String| crate::span!("process", "input" = req.as_str()))
                .record_result()
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response = service.call("test".to_string());
        let (req, send_response) = handle.next_request().await.unwrap();
        assert_eq!(req, "test");
        send_response.send_response("ok".to_string());
        assert_eq!(response.await.unwrap(), "ok");

        assert_spans_snapshot!(ctx, @r#"
        - name: process
          span_kind: Internal
          is_sampled: true
          attributes:
            input: test
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn test_nested_spans_with_record_result() {
        let ctx = TelemetryContext::new();

        let (mut service, mut handle) = tower_test::mock::spawn_with(|inner| {
            ServiceBuilder::new()
                .trace(|req: &String| crate::span!("outer", "request" = req.as_str()))
                .record_result()
                .trace(|_req: &String| crate::span!("inner"))
                .record_result()
                .service(inner)
        });

        assert!(service.poll_ready().is_ready());
        let response = service.call("test".to_string());
        let (req, send_response) = handle.next_request().await.unwrap();
        assert_eq!(req, "test");
        send_response.send_response("ok".to_string());
        assert_eq!(response.await.unwrap(), "ok");

        assert_spans_snapshot!(ctx, @r#"
        - name: inner
          span_kind: Internal
          has_parent: true
          is_sampled: true
          status: Ok
        - name: outer
          span_kind: Internal
          is_sampled: true
          attributes:
            request: test
          status: Ok
        "#);
    }
}
