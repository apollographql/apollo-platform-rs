/// Adds an event to the current span.
///
/// This macro provides a concise way to add events to the currently active span.
/// Events are timestamped annotations that can include attributes.
///
/// # Syntax
///
/// ```text
/// span_event!("event-name")
/// span_event!("event-name", "key" = "value")
/// span_event!("event-name", "key1" = value1, "key2" = value2)
/// ```
///
/// # Examples
///
/// ```ignore
/// use apollo_opentelemetry::{span, span_event};
/// use opentelemetry::trace::{TraceContextExt, FutureExt as _};
/// use opentelemetry::Context;
///
/// let span = span!("process-request");
/// let cx = Context::current_with_span(span);
///
/// async {
///     // Add a simple event
///     span_event!("starting-validation");
///
///     // Add an event with attributes
///     span_event!("validation-complete",
///         "items_validated" = 42i64,
///         "status" = "success"
///     );
/// }
/// .with_context(cx)
/// .await;
/// ```
///
/// # Optional Attributes
///
/// Attributes can be optional - if the value is `None` or if the `?` operator
/// short-circuits, the attribute is skipped:
///
/// ```ignore
/// // Option values - attribute skipped if None
/// let error_code: Option<i64> = None;
/// span_event!("completed", "error.code" = error_code);
///
/// // Use ? operator for chained access
/// span_event!("user-action", "user.name" = context.user?.name);
/// ```
#[macro_export]
macro_rules! span_event {
    // Simple event with just a name
    ($name:literal) => {{
        use $crate::__private::opentelemetry::trace::TraceContextExt;
        use $crate::__private::opentelemetry::Context;
        Context::current().span().add_event($name, vec![]);
    }};

    // Event with attributes - closure wrapping supports `?` operator
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::TraceContextExt;
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        use $crate::IntoValue;
        #[allow(clippy::redundant_closure_call)]
        let __attrs = [$(($key, (|| Some($value))().and_then(|__v| IntoValue::into_value(&__v)))),+];
        Context::current().span().add_event(
            $name,
            __attrs
                .into_iter()
                .filter_map(|(k, v)| v.map(|v| KeyValue::new(k, v)))
                .collect::<Vec<_>>()
        );
    }};
}

#[cfg(test)]
mod tests {
    use crate::span;
    use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
    use opentelemetry::Context;
    use opentelemetry::trace::{FutureExt as _, TraceContextExt};

    #[test]
    fn test_span_event_simple() {
        let ctx = TelemetryContext::new();

        let span = span!("parent");
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();

        span_event!("my-event");

        drop(_guard);

        assert_spans_snapshot!(ctx, @r#"
        - name: parent
          span_kind: Internal
          is_sampled: true
          events:
            - name: my-event
        "#);
    }

    #[test]
    fn test_span_event_with_attributes() {
        let ctx = TelemetryContext::new();

        let span = span!("parent");
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();

        span_event!("my-event", "key" = "value", "count" = 42i64);

        drop(_guard);

        assert_spans_snapshot!(ctx, @r#"
        - name: parent
          span_kind: Internal
          is_sampled: true
          events:
            - name: my-event
              attributes:
                count: "42"
                key: value
        "#);
    }

    #[tokio::test]
    async fn test_span_event_in_async() {
        let ctx = TelemetryContext::new();

        let span = span!("async-parent");
        let cx = Context::current_with_span(span);

        async {
            span_event!("async-event", "stage" = "processing");
        }
        .with_context(cx)
        .await;

        assert_spans_snapshot!(ctx, @r#"
        - name: async-parent
          span_kind: Internal
          is_sampled: true
          events:
            - name: async-event
              attributes:
                stage: processing
        "#);
    }

    #[test]
    fn test_span_event_with_chained_optional_attributes() {
        struct Inner {
            value: Option<String>,
        }
        struct Outer {
            inner: Option<Inner>,
        }
        let chained = Outer {
            inner: Some(Inner {
                value: Some("extracted".to_string()),
            }),
        };

        let ctx = TelemetryContext::new();

        let span = span!("parent");
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();

        span_event!("my-event", "user.name" = chained.inner?.value);

        drop(_guard);

        assert_spans_snapshot!(ctx, @r#"
        - name: parent
          span_kind: Internal
          is_sampled: true
          events:
            - name: my-event
              attributes:
                user.name: extracted
        "#);
    }

    #[test]
    fn test_span_event_with_chained_optional_attributes_none() {
        struct Inner {
            value: Option<String>,
        }
        struct Outer {
            inner: Option<Inner>,
        }
        // inner is None, so ? short-circuits and attribute is skipped
        let chained = Outer { inner: None };

        let ctx = TelemetryContext::new();

        let span = span!("parent");
        let cx = Context::current_with_span(span);
        let _guard = cx.attach();

        span_event!("my-event", "user.name" = chained.inner?.value);

        drop(_guard);

        assert_spans_snapshot!(ctx, @r#"
        - name: parent
          span_kind: Internal
          is_sampled: true
          events:
            - name: my-event
        "#);
    }
}
