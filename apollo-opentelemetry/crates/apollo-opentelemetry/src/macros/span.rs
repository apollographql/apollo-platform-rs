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
/// // Async block form - returns a Future with context attached
/// span!("span-name", async { /* code */ }).await
/// span!("span-name", kind: SpanKind::Server, async { /* code */ }).await
/// span!("span-name", "key" = "value", async { /* code */ }).await
///
/// // Using explicit tracer name
/// span!("tracer-name", "span-name")
/// span!("tracer-name", "span-name", { /* code */ })
/// span!("tracer-name", "span-name", async { /* code */ }).await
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
/// Use the async block form for async code:
///
/// ```ignore
/// use apollo_opentelemetry::span;
///
/// async fn handle_request() {
///     span!("handle-request", async {
///         // Context is active across all await points
///         do_work().await;
///     }).await;
/// }
/// ```
///
/// ## Spawned tasks
///
/// The async block form returns a Future, making it composable with
/// `tokio::spawn()`, `select!`, `join!`, etc. Context is automatically
/// captured when the span is created:
///
/// ```ignore
/// use apollo_opentelemetry::span;
///
/// async fn parent_task() {
///     span!("parent", async {
///         // Spawn a child task - context is captured at span creation
///         tokio::spawn(span!("child", async {
///             do_background_work().await;
///         })).await;
///     }).await;
/// }
/// ```
///
/// ## Optional attributes
///
/// Attributes can be optional - if the value is `None` or if the `?` operator
/// short-circuits, the attribute is skipped:
///
/// ```ignore
/// use apollo_opentelemetry::span;
///
/// // Option values - attribute skipped if None
/// let user_id: Option<i64> = Some(42);
/// span!("request", "user.id" = user_id);
///
/// // Use ? operator for chained access - attribute skipped if any part is None
/// span!("request", "user.name" = request.user?.profile?.name);
/// ```
///
/// [`SpanBuilder`]: opentelemetry::trace::SpanBuilder
#[macro_export]
macro_rules! span {
    // ============ Public API: Default tracer ============

    // Return span
    ($name:literal) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name)
    }};
    ($name:literal, kind: $kind:expr) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, kind: $kind)
    }};
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};

    // Sync block
    ($name:literal, { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, $($body)*)
    }};

    // Async block
    ($name:literal, async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};

    // ============ Public API: Explicit tracer ============

    // Return span
    ($tracer_name:literal, $name:literal) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        $crate::__span_impl!(@build tracer, $name)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        $crate::__span_impl!(@build tracer, $name, kind: $kind)
    }};
    ($tracer_name:literal, $name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+)
    }};

    // Sync block
    ($tracer_name:literal, $name:literal, { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr, { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@sync span, $($body)*)
    }};

    // Async block
    ($tracer_name:literal, $name:literal, async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr, async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
    ($tracer_name:literal, $name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ , async { $($body:tt)* }) => {{
        $crate::__span_impl!(@use);
        let tracer = $crate::__span_impl!(@tracer $tracer_name);
        let span = $crate::__span_impl!(@build tracer, $name, kind: $kind, attrs: $($key = $value),+);
        $crate::__span_impl!(@async span, $($body)*)
    }};
}

/// Internal implementation macro for `span!`. Not part of the public API.
#[doc(hidden)]
#[macro_export]
macro_rules! __span_impl {
    // Import all required types
    (@use) => {
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::global;
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::trace::{
            FutureExt as _, SpanBuilder, Tracer, TraceContextExt,
        };
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::Context;
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::KeyValue;
        #[allow(unused_imports)]
        use $crate::IntoValue;
    };

    // Get tracer - default uses crate name
    (@tracer) => {
        global::tracer(env!("CARGO_PKG_NAME"))
    };
    (@tracer $name:literal) => {
        global::tracer($name)
    };

    // Build span - various combinations
    (@build $tracer:expr, $name:literal) => {
        $tracer.start($name)
    };
    (@build $tracer:expr, $name:literal, kind: $kind:expr) => {
        $tracer.build(SpanBuilder::from_name($name).with_kind($kind))
    };
    // Closure wrapping supports `?` operator in attribute expressions
    (@build $tracer:expr, $name:literal, attrs: $($key:literal = $value:expr),+) => {{
        #[allow(clippy::redundant_closure_call)]
        let __attrs = [$(($key, (|| Some($value))().and_then(|__v| IntoValue::into_value(&__v)))),+];
        $tracer.build(
            SpanBuilder::from_name($name)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| KeyValue::new(k, v)))
                )
        )
    }};
    // Closure wrapping supports `?` operator in attribute expressions
    (@build $tracer:expr, $name:literal, kind: $kind:expr, attrs: $($key:literal = $value:expr),+) => {{
        #[allow(clippy::redundant_closure_call)]
        let __attrs = [$(($key, (|| Some($value))().and_then(|__v| IntoValue::into_value(&__v)))),+];
        $tracer.build(
            SpanBuilder::from_name($name)
                .with_kind($kind)
                .with_attributes(
                    __attrs
                        .into_iter()
                        .filter_map(|(k, v)| v.map(|v| KeyValue::new(k, v)))
                )
        )
    }};

    // Wrap span in sync block context
    (@sync $span:expr, $($body:tt)*) => {{
        let cx = Context::current_with_span($span);
        let _guard = cx.attach();
        $($body)*
    }};

    // Wrap span in async block context
    (@async $span:expr, $($body:tt)*) => {{
        let cx = Context::current_with_span($span);
        async { $($body)* }.with_context(cx)
    }};
}

/// Sets an attribute on the current span if the value is `Some`.
///
/// This is an internal macro used by `#[traced]` for return value attributes.
/// The attribute is only set if `IntoValue::into_value()` returns `Some`.
///
/// # Usage
///
/// ```ignore
/// // Within a span context:
/// __set_current_span_attr!("http.status", some_option_value);
/// __set_current_span_attr!("user.name", (|| obj.field()?.name())());
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __set_current_span_attr {
    ($key:literal, $value:expr) => {{
        #[allow(unused_imports)]
        use $crate::IntoValue;
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::Context;
        #[allow(unused_imports)]
        use $crate::__private::opentelemetry::trace::{Span as _, TraceContextExt as _};
        if let Some(__attr_val) = IntoValue::into_value(&$value) {
            Context::current().span().set_attribute(
                $crate::__private::opentelemetry::KeyValue::new($key, __attr_val),
            );
        }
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
        let result = span!("block-return", { 42 });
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

    // ============ Async block form tests ============

    #[tokio::test]
    async fn test_span_async_block_simple() {
        let ctx = TelemetryContext::new();
        span!("async-simple", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-simple
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_kind() {
        let ctx = TelemetryContext::new();
        span!("async-kind", kind: SpanKind::Server, async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-kind
          span_kind: Server
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_attributes() {
        let ctx = TelemetryContext::new();
        span!("async-attrs", "key" = "value", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-attrs
          span_kind: Internal
          is_sampled: true
          attributes:
            key: value
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_kind_and_attributes() {
        let ctx = TelemetryContext::new();
        span!("async-full", kind: SpanKind::Client, "method" = "GET", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-full
          span_kind: Client
          is_sampled: true
          attributes:
            method: GET
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_returns_value() {
        let ctx = TelemetryContext::new();
        let result = span!("async-return", async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            42
        })
        .await;
        assert_eq!(result, 42);
        assert_spans_snapshot!(ctx, @r#"
        - name: async-return
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_nested() {
        let ctx = TelemetryContext::new();
        span!("async-outer", async {
            span!("async-inner", async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            })
            .await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-inner
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: async-outer
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_with_span_event() {
        use crate::span_event;

        let ctx = TelemetryContext::new();
        span!("async-with-event", async {
            span_event!("async-event");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: async-with-event
          span_kind: Internal
          is_sampled: true
          events:
            - name: async-event
        "#);
    }

    #[tokio::test]
    async fn test_span_async_block_spawned_task() {
        // Verify that spawned tasks correctly propagate context without
        // needing .with_current_context() - the macro captures context at
        // span creation time.
        let ctx = TelemetryContext::new();
        span!("parent", async {
            tokio::spawn(span!("spawned-child", async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }))
            .await
            .unwrap();
        })
        .await;
        assert_spans_snapshot!(ctx, @r#"
        - name: spawned-child
          span_kind: Internal
          has_parent: true
          is_sampled: true
        - name: parent
          span_kind: Internal
          is_sampled: true
        "#);
    }

    // ============ Optional attribute tests ============

    #[test]
    fn test_span_with_optional_attribute_some() {
        let ctx = TelemetryContext::new();
        let value: Option<i64> = Some(42);
        drop(span!("opt-some", "count" = value));
        assert_spans_snapshot!(ctx, @r#"
        - name: opt-some
          span_kind: Internal
          is_sampled: true
          attributes:
            count: "42"
        "#);
    }

    #[test]
    fn test_span_with_optional_attribute_none() {
        let ctx = TelemetryContext::new();
        let value: Option<i64> = None;
        drop(span!("opt-none", "count" = value));
        assert_spans_snapshot!(ctx, @r#"
        - name: opt-none
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_mixed_optional_attributes() {
        let ctx = TelemetryContext::new();
        let present: Option<&str> = Some("hello");
        let absent: Option<i64> = None;
        drop(span!(
            "mixed-opts",
            "present" = present,
            "absent" = absent,
            "always" = "here"
        ));
        assert_spans_snapshot!(ctx, @r#"
        - name: mixed-opts
          span_kind: Internal
          is_sampled: true
          attributes:
            always: here
            present: hello
        "#);
    }

    #[test]
    fn test_span_with_chained_optional_attributes() {
        struct Inner {
            value: Option<String>,
        }
        struct Outer {
            inner: Option<Inner>,
        }
        let chained = Outer {
            inner: Some(Inner {
                value: Some("Alice".to_string()),
            }),
        };
        let ctx = TelemetryContext::new();
        // Simulate the pattern used for extraction with optional chaining
        drop(span!("extraction", "user.name" = chained.inner?.value));
        assert_spans_snapshot!(ctx, @r#"
        - name: extraction
          span_kind: Internal
          is_sampled: true
          attributes:
            user.name: Alice
        "#);
    }

    #[test]
    fn test_span_with_chained_optional_attributes_none() {
        struct Inner {
            value: Option<String>,
        }
        struct Outer {
            inner: Option<Inner>,
        }
        // inner is None, so ? short-circuits and attribute is skipped
        let chained = Outer { inner: None };
        let ctx = TelemetryContext::new();
        drop(span!("extraction-none", "user.name" = chained.inner?.value));
        assert_spans_snapshot!(ctx, @r#"
        - name: extraction-none
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_span_with_closure_extraction() {
        struct User {
            name: Option<String>,
        }
        let user = User {
            name: Some("Alice".to_string()),
        };
        let ctx = TelemetryContext::new();
        // Simulate the pattern used for extraction with optional chaining
        drop(span!("extraction", "user.name" = (|| user.name.as_ref())()));
        assert_spans_snapshot!(ctx, @r#"
        - name: extraction
          span_kind: Internal
          is_sampled: true
          attributes:
            user.name: Alice
        "#);
    }

    #[test]
    fn test_span_with_closure_extraction_none() {
        struct User {
            name: Option<String>,
        }
        let user = User { name: None };
        let ctx = TelemetryContext::new();
        drop(span!(
            "extraction-none",
            "user.name" = (|| user.name.as_ref())()
        ));
        assert_spans_snapshot!(ctx, @r#"
        - name: extraction-none
          span_kind: Internal
          is_sampled: true
        "#);
    }

    // ============ __set_current_span_attr! tests ============

    #[test]
    fn test_set_current_span_attr_some() {
        use crate::__set_current_span_attr;

        let ctx = TelemetryContext::new();
        span!("with-post-attr", {
            __set_current_span_attr!("post.attr", Some(123i64));
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-post-attr
          span_kind: Internal
          is_sampled: true
          attributes:
            post.attr: "123"
        "#);
    }

    #[test]
    fn test_set_current_span_attr_none() {
        use crate::__set_current_span_attr;

        let ctx = TelemetryContext::new();
        span!("with-skipped-attr", {
            __set_current_span_attr!("skipped", None::<i64>);
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-skipped-attr
          span_kind: Internal
          is_sampled: true
        "#);
    }

    #[test]
    fn test_set_current_span_attr_direct_value() {
        use crate::__set_current_span_attr;

        let ctx = TelemetryContext::new();
        span!("with-direct-attr", {
            __set_current_span_attr!("direct", "value");
        });
        assert_spans_snapshot!(ctx, @r#"
        - name: with-direct-attr
          span_kind: Internal
          is_sampled: true
          attributes:
            direct: value
        "#);
    }
}
