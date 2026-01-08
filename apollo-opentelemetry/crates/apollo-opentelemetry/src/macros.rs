//! Convenience macros for telemetry instrumentation.
//!
//! These macros provide ergonomic APIs for creating spans and other
//! telemetry primitives without verbose builder patterns.

/// Creates a new span using a [`SpanBuilder`].
///
/// This macro provides a concise syntax for creating spans with optional
/// attributes and span kind, using the OpenTelemetry SpanBuilder internally.
///
/// If no tracer is provided, the global tracer is used with the current
/// module path as the tracer name.
///
/// # Syntax
///
/// ```text
/// // Using global tracer (tracer name = module_path!())
/// span!("span-name")
/// span!("span-name", kind: SpanKind::Server)
/// span!("span-name", "key" = "value")
/// span!("span-name", kind: SpanKind::Client, "key" = value)
///
/// // Using explicit tracer
/// span!(tracer, "span-name")
/// span!(tracer, "span-name", kind: SpanKind::Server)
/// span!(tracer, "span-name", "key" = "value")
/// span!(tracer, "span-name", kind: SpanKind::Client, "key" = value)
/// ```
///
/// # Examples
///
/// ```ignore
/// use opentelemetry::trace::SpanKind;
/// use apollo_opentelemetry::span;
///
/// // Simple span using global tracer
/// let span = span!("my-operation");
///
/// // Span with kind
/// let span = span!("handle-request", kind: SpanKind::Server);
///
/// // Span with attributes
/// let span = span!("db-query",
///     "db.system" = "postgresql",
///     "db.operation" = "SELECT"
/// );
///
/// // Using explicit tracer
/// let tracer = opentelemetry::global::tracer("my-service");
/// let span = span!(tracer, "explicit-tracer-span");
/// ```
///
/// [`SpanBuilder`]: opentelemetry::trace::SpanBuilder
#[macro_export]
macro_rules! span {
    // ============ Global tracer variants ============

    // Simple span with just a name (global tracer)
    ($name:literal) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::Tracer;
        let tracer = global::tracer(module_path!());
        tracer.start($name)
    }};

    // Span with kind only (global tracer)
    ($name:literal, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        tracer.build(builder)
    }};

    // Span with attributes only (global tracer)
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // Span with kind and attributes (global tracer)
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        tracer.build(builder)
    }};

    // ============ Explicit tracer variants ============

    // Simple span with just a name (explicit tracer)
    ($tracer:expr, $name:expr) => {{
        use $crate::__private::opentelemetry::trace::Tracer;
        $tracer.start($name)
    }};

    // Span with kind only (explicit tracer)
    ($tracer:expr, $name:expr, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        $tracer.build(builder)
    }};

    // Span with attributes only (explicit tracer)
    ($tracer:expr, $name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        $tracer.build(builder)
    }};

    // Span with kind and attributes (explicit tracer)
    ($tracer:expr, $name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer};
        use $crate::__private::opentelemetry::KeyValue;
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        $tracer.build(builder)
    }};
}

/// Creates a span and makes it active for the duration of a scope.
///
/// Returns a guard that ends the span and restores the previous context when dropped.
/// This is useful for synchronous code where you want automatic span management.
///
/// If no tracer is provided, the global tracer is used with the current
/// module path as the tracer name.
///
/// # Syntax
///
/// ```text
/// // Using global tracer
/// let _guard = span_guard!("span-name");
/// let _guard = span_guard!("span-name", kind: SpanKind::Server);
/// let _guard = span_guard!("span-name", "key" = "value");
///
/// // Using explicit tracer
/// let _guard = span_guard!(tracer, "span-name");
/// ```
///
/// # Examples
///
/// ```ignore
/// use apollo_opentelemetry::span_guard;
///
/// fn process_request() {
///     let _guard = span_guard!("process-request");
///
///     // Do work here - span is active
///     // When _guard is dropped, span ends automatically
/// }
/// ```
#[macro_export]
macro_rules! span_guard {
    // ============ Global tracer variants ============

    // Simple span with just a name (global tracer)
    ($name:literal) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(module_path!());
        let span = tracer.start($name);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with kind only (global tracer)
    ($name:literal, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        let span = tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with attributes only (global tracer)
    ($name:literal, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        let span = tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with kind and attributes (global tracer)
    ($name:literal, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::global;
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let tracer = global::tracer(module_path!());
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        let span = tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // ============ Explicit tracer variants ============

    // Simple span with just a name (explicit tracer)
    ($tracer:expr, $name:expr) => {{
        use $crate::__private::opentelemetry::trace::{Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let span = $tracer.start($name);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with kind only (explicit tracer)
    ($tracer:expr, $name:expr, kind: $kind:expr) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::Context;
        let builder = SpanBuilder::from_name($name).with_kind($kind);
        let span = $tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with attributes only (explicit tracer)
    ($tracer:expr, $name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let builder = SpanBuilder::from_name($name)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        let span = $tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};

    // Span with kind and attributes (explicit tracer)
    ($tracer:expr, $name:expr, kind: $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::__private::opentelemetry::trace::{SpanBuilder, Tracer, TraceContextExt};
        use $crate::__private::opentelemetry::KeyValue;
        use $crate::__private::opentelemetry::Context;
        let builder = SpanBuilder::from_name($name)
            .with_kind($kind)
            .with_attributes([$(KeyValue::new($key, $value)),+]);
        let span = $tracer.build(builder);
        let cx = Context::current_with_span(span);
        cx.attach()
    }};
}

#[cfg(test)]
mod tests {
    use opentelemetry::trace::SpanKind;

    #[test]
    fn test_span_macro_with_global_tracer() {
        use opentelemetry::trace::SpanKind;

        // Simple span
        let _span = span!("simple");

        // Span with kind
        let _span = span!("with-kind", kind: SpanKind::Internal);

        // Span with attributes
        let _span = span!("with-attrs", "key" = "value");

        // Span with multiple attributes
        let _span = span!("multi-attrs", "string" = "value", "int" = 42i64);

        // Span with kind and attributes
        let _span = span!("full",
            kind: SpanKind::Client,
            "method" = "GET"
        );
    }

    #[test]
    fn test_span_macro_with_explicit_tracer() {
        let tracer = opentelemetry::global::tracer("test");

        // Simple span
        let _span = span!(tracer, "simple");

        // Span with kind
        let _span = span!(tracer, "with-kind", kind: SpanKind::Internal);

        // Span with attributes
        let _span = span!(tracer, "with-attrs", "key" = "value");

        // Span with kind and attributes
        let _span = span!(tracer, "full",
            kind: SpanKind::Client,
            "method" = "GET"
        );
    }

    #[test]
    fn test_span_guard_macro_with_global_tracer() {
        {
            let _guard = span_guard!("scoped");
        }

        {
            let _guard = span_guard!("with-kind", kind: SpanKind::Server);
        }

        {
            let _guard = span_guard!("with-attrs", "key" = "value");
        }

        {
            let _guard = span_guard!("full",
                kind: SpanKind::Internal,
                "attr" = "value"
            );
        }
    }

    #[test]
    fn test_span_guard_macro_with_explicit_tracer() {
        let tracer = opentelemetry::global::tracer("test");

        {
            let _guard = span_guard!(tracer, "scoped");
        }

        {
            let _guard = span_guard!(tracer, "with-kind", kind: SpanKind::Server);
        }

        {
            let _guard = span_guard!(tracer, "with-attrs", "key" = "value");
        }

        {
            let _guard = span_guard!(tracer, "full",
                kind: SpanKind::Internal,
                "attr" = "value"
            );
        }
    }
}
