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
    attrs.iter().all(|expected| match expected.value {
        None => span
            .attributes
            .iter()
            .all(|kv| kv.key.as_str() != expected.key),
        Some(matcher) => span
            .attributes
            .iter()
            .any(|kv| kv.key.as_str() == expected.key && matcher.matches_value(&kv.value)),
    })
}

/// Collects attribute mismatches for error reporting.
fn collect_span_attr_mismatches(span: &SpanData, attrs: &[ExpectedAttr<'_>]) -> Vec<String> {
    let mut mismatches = Vec::new();
    for expected in attrs {
        let actual = span
            .attributes
            .iter()
            .find(|kv| kv.key.as_str() == expected.key);
        match expected.value {
            None => {
                if let Some(kv) = actual {
                    mismatches.push(format!(
                        "  {}: expected absent, got {}",
                        expected.key,
                        describe_value(&kv.value),
                    ));
                }
            }
            Some(matcher) => {
                if let Some(kv) = actual {
                    if !matcher.matches_value(&kv.value) {
                        mismatches.push(format_type_mismatch(
                            expected.key,
                            matcher.expected_type(),
                            &matcher,
                            &describe_value(&kv.value),
                        ));
                    }
                } else {
                    mismatches.push(format_attr_not_found(expected.key));
                }
            }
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
/// You can specify assertions on the `kind` and `status` fields, and on the attributes of the span.
/// Attributes must come at the end.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_span};
/// use opentelemetry::trace::{SpanKind, Status, Tracer, TracerProvider, TraceContextExt as _};
/// use opentelemetry::KeyValue;
///
/// let ctx = TelemetryContext::new();
///
/// let provider = opentelemetry::global::tracer_provider();
/// let tracer = provider.tracer("test");
/// tracer.in_span("my-span", |cx| {
///     let span = cx.span();
///     span.set_attribute(KeyValue::new("interesting", "detail"));
///     span.set_status(Status::Ok);
/// });
///
/// // Assert by name
/// assert_span!(ctx, "my-span");
///
/// // Assert by name and kind
/// assert_span!(ctx, "my-span", kind = SpanKind::Internal);
///
/// // Assert by name, kind, status, and attributes
/// assert_span!(
///     ctx,
///     "my-span",
///     kind = SpanKind::Internal,
///     status = Status::Ok,
///     "interesting" = "detail",
/// );
///
/// // Assert an attribute is absent: prefix its key with `!`
/// assert_span!(ctx, "my-span", "interesting" = "detail", !"server.port");
/// ```
#[macro_export]
macro_rules! assert_span {
    // Entry points into the token muncher.
    // A seed assertion is provided for the concatenation to work right... We remove it at the end.
    ($ctx:expr, $name:expr) => {
        assert_span!(@munch s { unreachable!("macro-only") }, $ctx, $name, );
    };
    ($ctx:expr, $name:expr, $($tail:tt)*) => {
        assert_span!(@munch s { unreachable!("macro-only") }, $ctx, $name, $($tail)*,);
    };

    // A token muncher (https://fprijate.github.io/tlborm/pat-incremental-tt-munchers.html)
    // that accumulates assertions. This way users can write `kind = x` and `status = x` in any
    // order. Attributes must come at the end!
    // - The `$s` value is the argument name for the assertion function. It's threaded into the
    // macros from the top so it can be a hygienic reference.
    // - `$assertion` accumulates assertions.
    // - `$ctx` and `$name` are just passed through to the final output.

    // Munches `kind = SpanKind::Client`
    (@munch $s:ident { $($assertion:stmt);+ }, $ctx:expr, $name:expr, kind = $kind:expr, $($tail:tt)*) => {
        assert_span!(@munch $s {
            $($assertion);+;
            assert_eq!($s.span_kind, $kind, "span {:?} found but has the wrong kind", $s.name)
        }, $ctx, $name, $($tail)*);
    };

    // Munches `status = Status::Ok`
    (@munch $s:ident { $($assertion:stmt);+ }, $ctx:expr, $name:expr, status = $status:pat, $($tail:tt)*) => {
        assert_span!(@munch $s {
            $($assertion);+;
            assert!(matches!(&$s.status, $status), "span {:?} found but has the wrong status: {:?}", $s.name, $s.status)
        }, $ctx, $name, $($tail)*);
    };

    // Munches `status = Status::Error { description } if description.contains("something")`
    (@munch $s:ident { $($assertion:stmt);+ }, $ctx:expr, $name:expr, status = $status:pat if $guard:expr, $($tail:tt)*) => {
        assert_span!(@munch $s {
            $($assertion);+;
            assert!(matches!(&$s.status, $status if $guard), "span {:?} found but has the wrong status: {:?}", $s.name, $s.status)
        }, $ctx, $name, $($tail)*);
    };

    // Terminal munching rule without attribute filter
    (@munch $s:ident { $($assertion:stmt);+ }, $ctx:expr, $name:expr, ) => {{
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, &[], assert_span!(@assert_fn $s { $($assertion);+ }));
    }};

    // Terminal munching rule with attribute filter. Attributes are `"key" = value`
    // presence matchers and `!"key"` absence matchers, in any mix. The muncher
    // appends a trailing comma on entry, which `__build_attrs!` absorbs.
    (@munch $s:ident { $($assertion:stmt);+ }, $ctx:expr, $name:expr, $($attrs:tt)+) => {{
        let attrs = $crate::__build_attrs!($($attrs)+);
        $crate::private::assert_span_with_attrs(&$ctx.spans(), $name, &attrs, assert_span!(@assert_fn $s { $($assertion);+ }));
    }};

    // Post-munching helper to generate the assertion function.
    // If we only have the no-op seed assertion, don't generate one!
    (@assert_fn $s:ident { $noop:stmt }) => { None };
    (@assert_fn $s:ident { $noop:stmt; $($assertion:stmt);+ }) => {
        Some(&|$s: &$crate::private::SpanData| {
            $($assertion)+
        })
    };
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
