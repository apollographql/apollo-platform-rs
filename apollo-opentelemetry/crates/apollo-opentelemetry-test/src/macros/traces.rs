//! Trace assertion and snapshot macros.

use std::fmt::Debug;

use opentelemetry::trace::SpanKind;
use opentelemetry_sdk::trace::SpanData;

use super::value_match::describe_value;
use super::{ExpectedAttr, format_attr_not_found, format_type_mismatch};

/// Finds a span matching the name and optional kind.
pub fn find_span<'a>(
    spans: &'a [SpanData],
    name: &str,
    kind: Option<&SpanKind>,
) -> Option<&'a SpanData> {
    spans.iter().find(|s| {
        let name_matches = s.name == name;
        let kind_matches = kind.map(|k| s.span_kind == *k).unwrap_or(true);
        name_matches && kind_matches
    })
}

/// Checks if a span's attributes match all expected attributes.
pub fn span_attrs_match(span: &SpanData, attrs: &[ExpectedAttr<'_>]) -> bool {
    attrs.iter().all(|expected| {
        span.attributes
            .iter()
            .any(|kv| kv.key.as_str() == expected.key && expected.value.matches_value(&kv.value))
    })
}

/// Collects attribute mismatches for error reporting.
fn collect_span_attr_mismatches(span: &SpanData, attrs: &[ExpectedAttr<'_>]) -> Vec<String> {
    let mut mismatches = Vec::new();
    for expected in attrs {
        if let Some(kv) = span
            .attributes
            .iter()
            .find(|kv| kv.key.as_str() == expected.key)
        {
            if !expected.value.matches_value(&kv.value) {
                mismatches.push(format_type_mismatch(
                    expected.key,
                    expected.value.expected_type(),
                    &expected.value,
                    &describe_value(&kv.value),
                ));
            }
        } else {
            mismatches.push(format_attr_not_found(expected.key));
        }
    }
    mismatches
}

/// Asserts a span exists with the given name, optional kind, and attributes.
pub fn assert_span_with_attrs(
    spans: &[SpanData],
    name: &str,
    kind: Option<&SpanKind>,
    kind_for_error: Option<&dyn Debug>,
    attrs: &[ExpectedAttr<'_>],
) {
    let matching = find_span(spans, name, kind).filter(|span| span_attrs_match(span, attrs));

    if matching.is_some() {
        return;
    }

    // Not found - provide detailed error
    if let Some(span) = find_span(spans, name, kind) {
        let mismatches = collect_span_attr_mismatches(span, attrs);
        if !mismatches.is_empty() {
            match kind_for_error {
                Some(k) => panic!(
                    "span {:?} with kind {:?} found but attribute mismatch:\n{}",
                    name,
                    k,
                    mismatches.join("\n")
                ),
                None => panic!(
                    "span {:?} found but attribute mismatch:\n{}",
                    name,
                    mismatches.join("\n")
                ),
            }
        }
    }

    // List available spans for debugging
    let available: Vec<_> = spans.iter().map(|s| s.name.as_ref()).collect();

    match kind_for_error {
        Some(k) => panic!(
            "expected span {:?} with kind {:?} not found in {:?}",
            name, k, available
        ),
        None => panic!("expected span {:?} not found in {:?}", name, available),
    }
}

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
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, None, None, &[]);
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr) => {{
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, Some(&$kind), Some(&$kind), &[]);
    }};
    ($ctx:expr, $name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, None, None, attrs);
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, Some(&$kind), Some(&$kind), attrs);
    }};
}

/// Asserts spans from the context against a snapshot.
///
/// # Examples
///
/// File snapshot (auto-named from test function):
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
/// use opentelemetry::trace::{Tracer, TracerProvider};
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |_| {});
///
/// assert_spans_snapshot!(ctx);
/// ```
///
/// File snapshot with explicit name:
///
/// ```no_run
/// use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
/// use opentelemetry::trace::{Tracer, TracerProvider};
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |_| {});
///
/// assert_spans_snapshot!("my_snapshot_name", ctx);
/// ```
///
/// Inline snapshot:
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_spans_snapshot};
/// use opentelemetry::trace::{Tracer, TracerProvider};
///
/// let ctx = TelemetryContext::new();
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |_| {});
///
/// assert_spans_snapshot!(ctx, @r"
/// - name: my-span
///   span_kind: Internal
///   is_sampled: true
/// ");
/// ```
#[macro_export]
macro_rules! assert_spans_snapshot {
    // Inline snapshot
    ($ctx:expr, @$snapshot:literal) => {{
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!(serializable, @$snapshot);
    }};
    // Named file snapshot
    ($name:expr, $ctx:expr) => {{
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        $crate::insta::assert_yaml_snapshot!($name, serializable);
    }};
    // Auto-named file snapshot (derives name from test function)
    ($ctx:expr) => {{
        let serializable: Vec<$crate::private::Span> =
            $ctx.spans().into_iter().map(Into::into).collect();
        let name = $crate::stdext::function_name!().rsplit("::").next().unwrap();
        $crate::insta::assert_yaml_snapshot!(name, serializable);
    }};
}
