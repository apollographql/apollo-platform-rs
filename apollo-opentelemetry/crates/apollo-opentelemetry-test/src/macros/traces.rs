//! Trace assertion and snapshot macros.

use std::collections::BTreeSet;
use std::panic::RefUnwindSafe;

use opentelemetry_sdk::trace::SpanData;

use super::value_match::describe_value;
use super::{ExpectedAttr, format_attr_not_found, format_type_mismatch};

/// Iterate over spans matching the name.
fn named_spans<'a>(spans: &'a [SpanData], name: &str) -> impl Iterator<Item = &'a SpanData> {
    spans.iter().filter(move |s| s.name == name)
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
    attrs: &[ExpectedAttr<'_>],
    assert: Option<&(dyn Fn(&SpanData) + RefUnwindSafe)>,
) {
    let mut matching = named_spans(spans, name).filter(|span| span_attrs_match(span, attrs));

    if let Some(assert) = assert {
        let mut first_panic = None;
        for span in matching {
            let Err(panic) = std::panic::catch_unwind(|| assert(span)) else {
                // Found a match that doesn't panic
                return;
            };

            _ = first_panic.get_or_insert(panic);
        }

        // Continue panicking if we didn't get a successful result
        if let Some(payload) = first_panic {
            std::panic::resume_unwind(payload);
        }
    } else if matching.next().is_some() {
        // We're happy with this match!
        return;
    }

    // Can't find span with name/attrs
    if let Some(span) = named_spans(spans, name).next() {
        let mismatches = collect_span_attr_mismatches(span, attrs);
        if !mismatches.is_empty() {
            let mismatches = mismatches.join("\n");
            panic!("span {name:?} found but attribute mismatch:\n{mismatches}");
        }
    }

    // Not found - provide detailed error
    // List available spans for debugging
    let available: BTreeSet<_> = spans.iter().map(|s| s.name.as_ref()).collect();
    panic!("expected span {name:?} not found in {available:?}");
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
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, &[], None);
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr) => {{
        use $crate::private::SpanData;
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, &[], Some(&|s: &SpanData| {
            assert_span!(@assert_kind s $kind);
        }));
    }};
    ($ctx:expr, $name:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, attrs, None);
    }};
    ($ctx:expr, $name:expr, kind = $kind:expr, $($key:literal = $value:expr),+ $(,)?) => {{
        use $crate::private::{ExpectedAttr, AttributeMatcher, SpanData};
        let attrs: &[ExpectedAttr<'_>] = &[$(ExpectedAttr { key: $key, value: &$value as &dyn AttributeMatcher }),+];
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, attrs, Some(&|s: &SpanData| {
            assert_span!(@assert_kind s $kind);
        }));
    }};

    (@assert_kind $span:ident $kind:expr) => {
        assert_eq!($span.span_kind, $kind, "span {:?} found but has the wrong kind", $span.name);
    }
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
