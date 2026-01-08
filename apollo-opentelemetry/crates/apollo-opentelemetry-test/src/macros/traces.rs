//! Trace assertion and snapshot macros.

/// Asserts that a span with the given name exists in the context.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_span};
/// use opentelemetry::trace::{SpanKind, Tracer, TracerProvider};
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |_| {});
///
/// // Assert by name
/// assert_span!(ctx, "my-span");
///
/// // Assert by name and kind
/// assert_span!(ctx, "my-span", kind = SpanKind::Internal);
/// ```
#[macro_export]
macro_rules! assert_span {
    ($ctx:expr, $name:expr) => {{
        let spans = $ctx.spans();
        assert!(
            spans.iter().any(|s| s.name == $name),
            "expected span {:?} not found in {:?}",
            $name,
            spans.iter().map(|s| s.name.as_ref()).collect::<Vec<_>>()
        );
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr) => {{
        let spans = $ctx.spans();
        assert!(
            spans.iter().any(|s| s.name == $name && s.span_kind == $kind),
            "expected span {:?} with kind {:?} not found",
            $name,
            $kind
        );
    }};
    ($ctx:expr, $name:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use $crate::private::AttributeMatcher;
        let spans = $ctx.spans();
        let matching = spans.iter().find(|s| {
            s.name == $name && {
                $(s.attributes.iter().any(|kv| kv.key.as_str() == $key && $value.matches_value(&kv.value)) &&)+ true
            }
        });
        if matching.is_none() {
            // Find span by name to provide detailed type mismatch info
            if let Some(span) = spans.iter().find(|s| s.name == $name) {
                let mut mismatches = Vec::new();
                $(
                    if let Some(kv) = span.attributes.iter().find(|kv| kv.key.as_str() == $key) {
                        if !$value.matches_value(&kv.value) {
                            mismatches.push(format!(
                                "  {}: expected {} with value {:?}, got {}",
                                $key,
                                $value.expected_type(),
                                $value,
                                $crate::private::describe_value(&kv.value)
                            ));
                        }
                    } else {
                        mismatches.push(format!("  {}: attribute not found", $key));
                    }
                )+
                if !mismatches.is_empty() {
                    panic!(
                        "span {:?} found but attribute mismatch:\n{}",
                        $name,
                        mismatches.join("\n")
                    );
                }
            }
            panic!(
                "expected span {:?} not found. Available spans: {:?}",
                $name,
                spans.iter().map(|s| s.name.as_ref()).collect::<Vec<_>>()
            );
        }
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr, $($key:expr => $value:expr),+ $(,)?) => {{
        use $crate::private::AttributeMatcher;
        let spans = $ctx.spans();
        let matching = spans.iter().find(|s| {
            s.name == $name && s.span_kind == $kind && {
                $(s.attributes.iter().any(|kv| kv.key.as_str() == $key && $value.matches_value(&kv.value)) &&)+ true
            }
        });
        if matching.is_none() {
            // Find span by name to provide detailed type mismatch info
            if let Some(span) = spans.iter().find(|s| s.name == $name && s.span_kind == $kind) {
                let mut mismatches = Vec::new();
                $(
                    if let Some(kv) = span.attributes.iter().find(|kv| kv.key.as_str() == $key) {
                        if !$value.matches_value(&kv.value) {
                            mismatches.push(format!(
                                "  {}: expected {} with value {:?}, got {}",
                                $key,
                                $value.expected_type(),
                                $value,
                                $crate::private::describe_value(&kv.value)
                            ));
                        }
                    } else {
                        mismatches.push(format!("  {}: attribute not found", $key));
                    }
                )+
                if !mismatches.is_empty() {
                    panic!(
                        "span {:?} with kind {:?} found but attribute mismatch:\n{}",
                        $name,
                        $kind,
                        mismatches.join("\n")
                    );
                }
            }
            panic!(
                "expected span {:?} with kind {:?} not found",
                $name,
                $kind
            );
        }
    }};
}

/// Asserts spans from the context against a file snapshot.
///
/// The snapshot name is automatically derived from the test function name.
/// Use this in `#[test]` functions to generate snapshot files for review.
#[macro_export]
macro_rules! assert_spans_snapshot {
    ($ctx:expr) => {{
        fn f() {}
        fn type_name_of<T>(_: T) -> &'static str {
            std::any::type_name::<T>()
        }
        let name = type_name_of(f);
        let name = &name[..name.len() - 3];
        let name = name.rsplit("::").next().unwrap_or(name);
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
    ($name:expr, $ctx:expr) => {{
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
}

/// Asserts spans from the context against an inline snapshot.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot_inline};
/// use opentelemetry::trace::{Tracer, TracerProvider};
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |_| {});
///
/// assert_spans_snapshot_inline!(ctx, @r"
/// - name: my-span
///   span_kind: Internal
///   is_sampled: true
/// ");
/// ```
#[macro_export]
macro_rules! assert_spans_snapshot_inline {
    ($ctx:expr, @$snapshot:literal) => {{
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
}
