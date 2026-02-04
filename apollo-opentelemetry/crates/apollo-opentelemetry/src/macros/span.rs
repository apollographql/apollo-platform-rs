/// Creates a new span using a [`SpanBuilder`].
///
/// This macro provides a concise syntax for creating spans with optional
/// attributes and span kind, using the OpenTelemetry SpanBuilder internally.
///
/// By default, the tracer name is the crate name (`CARGO_PKG_NAME`). You can
/// override this by providing an explicit tracer name as the first argument.
///
/// # Syntax
///
/// ```text
/// // Returns the span (caller manages lifetime)
/// span!("span-name")
/// span!("span-name", kind: SpanKind::Server)
/// span!("span-name", "key" = "value")
/// span!("span-name", kind: SpanKind::Client, "key" = value)
///
/// // Block form - span is active for the block (sync code only)
/// span!("span-name", { /* code */ })
/// span!("span-name", kind: SpanKind::Server, { /* code */ })
/// span!("span-name", "key" = "value", { /* code */ })
/// span!("span-name", kind: SpanKind::Client, "key" = value, { /* code */ })
///
/// // Using explicit tracer name
/// span!("tracer-name", "span-name")
/// span!("tracer-name", "span-name", { /* code */ })
/// ```
///
/// # Examples
///
/// ## Synchronous code
///
/// ```ignore
/// use opentelemetry::trace::SpanKind;
/// use apollo_opentelemetry::span;
///
/// // Block form - span is automatically active for the block
/// span!("process-request", {
///     do_work();
///     do_more_work();
/// });
///
/// // Or manage the span lifetime manually
/// fn process_request() {
///     let _span = span!("process-request");
///     // Span is active until dropped at end of scope
/// }
///
/// // With kind and attributes
/// span!("db-query", kind: SpanKind::Client, "db.system" = "postgresql", {
///     execute_query();
/// });
/// ```
///
/// ## Async code
///
/// For async code, wrap your future with the span's context:
///
/// ```ignore
/// use opentelemetry::trace::{FutureExt as _, TraceContextExt};
/// use opentelemetry::Context;
/// use apollo_opentelemetry::span;
///
/// async fn handle_request() {
///     let span = span!("handle-request");
///     let cx = Context::current_with_span(span);
///
///     async {
///         // Context is active across all await points
///         do_work().await;
///     }
///     .with_context(cx)
///     .await;
/// }
/// ```
///
/// ## Spawned tasks
///
/// For spawned tasks, propagate context with `with_current_context()`:
///
/// ```ignore
/// use opentelemetry::trace::{FutureExt as _, TraceContextExt};
/// use opentelemetry::Context;
/// use apollo_opentelemetry::span;
///
/// async fn parent_task() {
///     let span = span!("parent");
///     let cx = Context::current_with_span(span);
///
///     async {
///         // Child task inherits the parent context
///         tokio::spawn(
///             async {
///                 let _child = span!("child");
///             }
///             .with_current_context()
///         ).await;
///     }
///     .with_context(cx)
///     .await;
/// }
/// ```
///
/// [`SpanBuilder`]: opentelemetry::trace::SpanBuilder
#[macro_export]
macro_rules! span {
    // ============ Default tracer (CARGO_PKG_NAME) ============

    // Simple span with just a name
    ($name:literal) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::Tracer;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        tracer.start($name)
    }};

    // Span with kind only
    ($name:literal, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        tracer.build(builder)
    }};

    // Span with attributes only
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // Span with kind and attributes
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // ============ Explicit tracer name ============

    // Simple span with tracer and name
    ($tracer_name:literal, $name:literal) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::Tracer;
        let tracer = global::tracer($tracer_name);
        tracer.start($name)
    }};

    // Span with tracer, name, and kind
    ($tracer_name:literal, $name:literal, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        let tracer = global::tracer($tracer_name);
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        tracer.build(builder)
    }};

    // Span with tracer, name, and attributes
    ($tracer_name:literal, $name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer($tracer_name);
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // Span with tracer, name, kind, and attributes
    ($tracer_name:literal, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer($tracer_name);
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // ============ Block form (sync only) - default tracer ============

    // Simple span with block
    ($name:literal, { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let span = global::tracer(env!("CARGO_PKG_NAME")).start($name);
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with kind and block
    ($name:literal, kind: $kind:expr, { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let span = tracer.build(SpanBuilder::from_name($name).with_kind($kind));
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with attributes and block
    ($name:literal, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let span = tracer.build(
            SpanBuilder::from_name($name)
                .with_attributes([$(KeyValue::new($key, $value)),+])
        );
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with kind, attributes, and block
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(env!("CARGO_PKG_NAME"));
        let span = tracer.build(
            SpanBuilder::from_name($name)
                .with_kind($kind)
                .with_attributes([$(KeyValue::new($key, $value)),+])
        );
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // ============ Block form (sync only) - explicit tracer ============

    // Span with tracer, name, and block
    ($tracer_name:literal, $name:literal, { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let span = global::tracer($tracer_name).start($name);
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with tracer, name, kind, and block
    ($tracer_name:literal, $name:literal, kind: $kind:expr, { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer($tracer_name);
        let span = tracer.build(SpanBuilder::from_name($name).with_kind($kind));
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with tracer, name, attributes, and block
    ($tracer_name:literal, $name:literal, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer($tracer_name);
        let span = tracer.build(
            SpanBuilder::from_name($name)
                .with_attributes([$(KeyValue::new($key, $value)),+])
        );
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Span with tracer, name, kind, attributes, and block
    ($tracer_name:literal, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer($tracer_name);
        let span = tracer.build(
            SpanBuilder::from_name($name)
                .with_kind($kind)
                .with_attributes([$(KeyValue::new($key, $value)),+])
        );
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();
        $($body)*
    }};
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
    use opentelemetry::trace::SpanKind;

    #[test]
    fn test_span_simple() {
        let ctx = TelemetryContext::new();
        drop(span!("simple"));
        assert_spans_snapshot!(ctx, @r#"
        - name: simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_kind() {
        let ctx = TelemetryContext::new();
        drop(span!("with-kind", kind: SpanKind::Server));
        assert_spans_snapshot!(ctx, @r#"
        - name: with-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_attributes() {
        let ctx = TelemetryContext::new();
        drop(span!("with-attrs", "key" = "value", "count" = 42i64));
        assert_spans_snapshot!(ctx, @r#"
        - name: with-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            count: "42"
            key: value
        "#);
    }

    #[test]
    fn test_span_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        drop(span!("full", kind: SpanKind::Client, "method" = "GET"));
        assert_spans_snapshot!(ctx, @r#"
        - name: full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    #[test]
    fn test_span_with_explicit_tracer() {
        let ctx = TelemetryContext::new();
        drop(span!("my-component", "explicit", kind: SpanKind::Internal, "key" = "value"));
        assert_spans_snapshot!(ctx, @r#"
        - name: explicit
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[tokio::test]
    async fn test_span_in_async() {
        let ctx = TelemetryContext::new();

        let span = span!("async-operation");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        drop(span);

        assert_spans_snapshot!(ctx, @r#"
        - name: async-operation
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_context_propagation() {
        use opentelemetry::Context;
        use opentelemetry::trace::{FutureExt as _, TraceContextExt};

        let ctx = TelemetryContext::new();

        let parent_span = span!("parent");
        let parent_cx = Context::current_with_span(parent_span);

        async {
            tokio::spawn(
                async {
                    drop(span!("child"));
                }
                .with_current_context(),
            )
            .await
            .unwrap();
        }
        .with_context(parent_cx)
        .await;

        assert_spans_snapshot!(ctx, @r#"
        - name: child
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: parent
          span_kind: Internal
          is_sampled: true
        "#);
    }

    // ============ Block form tests ============

    #[test]
    fn test_span_block_simple() {
        let ctx = TelemetryContext::new();
        span!("block-simple", {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: block-simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_block_with_kind() {
        let ctx = TelemetryContext::new();
        span!("block-kind", kind: SpanKind::Server, {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: block-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_block_with_attributes() {
        let ctx = TelemetryContext::new();
        span!("block-attrs", "key" = "value", {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: block-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[test]
    fn test_span_block_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        span!("block-full", kind: SpanKind::Client, "method" = "GET", {
            // work happens here
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: block-full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    #[test]
    fn test_span_block_returns_value() {
        let ctx = TelemetryContext::new();
        let result = span!("block-return", {
            42
        });
        assert_eq!(result, 42);
        assert_spans_snapshot!(ctx, @r#"
        - name: block-return
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_block_nested() {
        let ctx = TelemetryContext::new();
        span!("outer", {
            span!("inner", {
                // nested work
            });
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: inner
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: outer
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_block_with_span_event() {
        use crate::span_event;

        let ctx = TelemetryContext::new();
        span!("with-event", {
            span_event!("something-happened");
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-event
          span_kind: Internal
          is_sampled: true
          events:
            - name: something-happened
        "#);
    }
}
