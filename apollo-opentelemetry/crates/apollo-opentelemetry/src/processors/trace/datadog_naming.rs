//! Datadog span naming processor.
//!
//! Translates OTel span names into Datadog's two-field naming model:
//! `operation.name` (low-cardinality operation type) and `resource.name`
//! (specific resource within that type).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Debug;
use std::time::Duration;

use parking_lot::Mutex;

use opentelemetry::trace::SpanId;
use opentelemetry::{Context, KeyValue};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that sets Datadog's `operation.name` and `resource.name` attributes.
///
/// The span name at creation time becomes `operation.name`. If `update_name` was called
/// after routing, the final name becomes `resource.name` and `span.name` is restored to
/// the low-cardinality starting value so OTLP exporters carry the correct label.
///
/// When `update_name` was not called, only `operation.name` is set.
pub(crate) struct DatadogSpanRenamingProcessor<P> {
    inner: P,
    // Keyed by SpanId; populated in on_start before any update_name call can change the
    // name. Stored on the processor rather than as a span attribute so the value never
    // appears in the SpanData seen by other exporters.
    starting_names: Mutex<HashMap<SpanId, String>>,
}

impl<P: Debug> Debug for DatadogSpanRenamingProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogSpanRenamingProcessor")
            .field("inner", &self.inner)
            .finish()
    }
}

impl<P> DatadogSpanRenamingProcessor<P> {
    pub(crate) fn new(inner: P) -> Self {
        Self {
            inner,
            starting_names: Mutex::new(HashMap::new()),
        }
    }
}

impl<P: SpanProcessor> SpanProcessor for DatadogSpanRenamingProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        // Stash the name before any update_name call can change it.
        // exported_data() returns None for non-recording spans, which never reach
        // on_end, so skipping them here is correct.
        if let Some(data) = span.exported_data() {
            self.starting_names
                .lock()
                .insert(data.span_context.span_id(), data.name.to_string());
        }
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        let span_id = span.span_context.span_id();
        let operation_name = self
            .starting_names
            .lock()
            .remove(&span_id)
            .unwrap_or_else(|| span.name.to_string());

        // Only add resource.name when the final span name (set by update_name after
        // routing) differs from the starting name — that difference carries the
        // high-cardinality resource identity.
        if span.name.as_ref() != operation_name {
            span.attributes
                .push(KeyValue::new("resource.name", span.name.to_string()));
        }

        span.attributes
            .push(KeyValue::new("operation.name", operation_name.clone()));

        // Restore the low-cardinality starting name as span.name so OTLP exporters
        // send the correct value in the proto span name field rather than the routed
        // resource.
        span.name = Cow::Owned(operation_name);

        self.inner.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.inner.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.inner.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.inner.set_resource(resource);
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::time::SystemTime;

    use opentelemetry::KeyValue;
    use opentelemetry::trace::{
        SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId, TraceState,
    };

    use super::super::test_helpers::CapturingProcessor;
    use super::*;

    // ── Test helpers ──────────────────────────────────────────────────────────

    fn make_span(kind: SpanKind, name: &'static str, attrs: Vec<KeyValue>) -> SpanData {
        SpanData {
            span_context: SpanContext::new(
                TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
                SpanId::from_hex("0102030405060708").unwrap(),
                TraceFlags::SAMPLED,
                false,
                TraceState::default(),
            ),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            name: Cow::Borrowed(name),
            span_kind: kind,
            start_time: SystemTime::now(),
            end_time: SystemTime::now(),
            attributes: attrs,
            dropped_attributes_count: 0,
            events: opentelemetry_sdk::trace::SpanEvents::default(),
            links: opentelemetry_sdk::trace::SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: opentelemetry::InstrumentationScope::builder("test-lib").build(),
        }
    }

    fn get_attr<'a>(span: &'a SpanData, key: &str) -> Option<&'a str> {
        span.attributes.iter().find_map(|kv| {
            if kv.key.as_str() == key {
                match &kv.value {
                    opentelemetry::Value::String(s) => Some(s.as_ref()),
                    _ => None,
                }
            } else {
                None
            }
        })
    }

    fn processor() -> (
        DatadogSpanRenamingProcessor<CapturingProcessor>,
        CapturingProcessor,
    ) {
        let cap = CapturingProcessor::default();
        let proc = DatadogSpanRenamingProcessor::new(cap.clone());
        (proc, cap)
    }

    /// Stash a starting name as if on_start had run for the given SpanId.
    fn stash(proc: &DatadogSpanRenamingProcessor<impl SpanProcessor>, id: SpanId, name: &str) {
        proc.starting_names.lock().insert(id, name.to_string());
    }

    fn span_id() -> SpanId {
        SpanId::from_hex("0102030405060708").unwrap()
    }

    // ── on_start via real SDK tracer ──────────────────────────────────────────

    #[test]
    fn on_start_captures_name_before_update_name() {
        // Tests the actual on_start code path via a real SdkTracerProvider rather
        // than writing directly into starting_names. This exercises the exported_data()
        // call and ensures names are stashed before update_name can change them.
        use opentelemetry::trace::{Span, Tracer, TracerProvider as _};
        use opentelemetry_sdk::trace::SdkTracerProvider;

        let cap = CapturingProcessor::default();
        let proc = DatadogSpanRenamingProcessor::new(cap.clone());
        let provider = SdkTracerProvider::builder()
            .with_span_processor(proc)
            .build();

        let tracer = provider.tracer("test");
        let mut span = tracer.start("http.server.request");
        span.update_name("GET /users/123");
        span.end();
        let _ = provider.force_flush();

        let spans = cap.captured();
        assert!(!spans.is_empty(), "no spans captured");
        assert_eq!(
            get_attr(&spans[0], "operation.name"),
            Some("http.server.request")
        );
        assert_eq!(get_attr(&spans[0], "resource.name"), Some("GET /users/123"));
        assert_eq!(spans[0].name.as_ref(), "http.server.request");
    }

    // ── Starting name stashed via on_start ────────────────────────────────────

    #[test]
    fn starting_name_becomes_operation_name_and_final_name_becomes_resource() {
        let (proc, cap) = processor();
        stash(&proc, span_id(), "http.server.request");
        proc.on_end(make_span(SpanKind::Server, "GET /users/{id}", vec![]));

        let spans = cap.captured();
        assert_eq!(
            get_attr(&spans[0], "operation.name"),
            Some("http.server.request")
        );
        assert_eq!(
            get_attr(&spans[0], "resource.name"),
            Some("GET /users/{id}")
        );
        assert_eq!(spans[0].name.as_ref(), "http.server.request");
    }

    #[test]
    fn span_name_is_restored_to_starting_name() {
        let (proc, cap) = processor();
        stash(&proc, span_id(), "http.server.request");
        proc.on_end(make_span(SpanKind::Server, "GET /foo", vec![]));

        let spans = cap.captured();
        assert_eq!(spans[0].name.as_ref(), "http.server.request");
    }

    #[test]
    fn resource_name_omitted_when_span_name_unchanged() {
        let (proc, cap) = processor();
        // Final span name matches the starting name — update_name was never called.
        stash(&proc, span_id(), "http.server.request");
        proc.on_end(make_span(SpanKind::Server, "http.server.request", vec![]));

        let spans = cap.captured();
        assert_eq!(
            get_attr(&spans[0], "operation.name"),
            Some("http.server.request")
        );
        assert_eq!(get_attr(&spans[0], "resource.name"), None);
    }

    // ── No starting name: operation.name falls back to current span name ──────

    #[test]
    fn no_starting_name_uses_current_span_name_as_operation_name() {
        let (proc, cap) = processor();
        proc.on_end(make_span(SpanKind::Server, "http.server.request", vec![]));

        let spans = cap.captured();
        assert_eq!(
            get_attr(&spans[0], "operation.name"),
            Some("http.server.request")
        );
        assert_eq!(get_attr(&spans[0], "resource.name"), None);
    }

    #[test]
    fn starting_name_entry_removed_after_on_end() {
        let (proc, _cap) = processor();
        stash(&proc, span_id(), "http.server.request");
        proc.on_end(make_span(SpanKind::Server, "GET /foo", vec![]));

        assert!(proc.starting_names.lock().is_empty());
    }
}
