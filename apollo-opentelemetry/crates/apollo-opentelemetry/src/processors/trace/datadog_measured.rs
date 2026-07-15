//! Datadog APM measuring processor.
//!
//! Sets `_dd.measured` on spans so the Datadog agent computes RED metrics
//! (requests, errors, duration) for them.

use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::trace::SpanKind;
use opentelemetry::{Context, KeyValue};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that controls Datadog APM metric generation via `_dd.measured`.
///
/// By default, non-[`SpanKind::Internal`] spans are marked measured (`_dd.measured: 1`)
/// and Internal spans are suppressed (`_dd.measured: 0`). To measure a specific Internal
/// span, set `_dd.measured: 1` on it directly in instrumentation — this processor will
/// detect the attribute and leave it in place.
///
/// Place this processor before exporters in the provider chain.
pub(crate) struct DatadogMeasuredProcessor<P> {
    inner: P,
}

impl<P: Debug> Debug for DatadogMeasuredProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogMeasuredProcessor")
            .field("inner", &self.inner)
            .finish()
    }
}

impl<P> DatadogMeasuredProcessor<P> {
    pub(crate) fn new(inner: P) -> Self {
        Self { inner }
    }
}

impl<P: SpanProcessor> SpanProcessor for DatadogMeasuredProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        // If instrumentation has already set _dd.measured, respect it. Otherwise
        // apply the default: measure all non-Internal spans, suppress Internal ones.
        let explicit = find_measured(&span);
        let measured = explicit.unwrap_or(span.span_kind != SpanKind::Internal);

        if explicit.is_none() {
            span.attributes
                .push(KeyValue::new("_dd.measured", i64::from(measured)));
        }

        // Native msgpack path: the v0.5 encoder reads the measuring flag from TraceState
        // via the DatadogTraceState trait. Always set explicitly to override any value
        // inherited from a parent's trace state.
        #[cfg(feature = "datadog")]
        {
            use opentelemetry::trace::SpanContext;
            use opentelemetry_datadog::DatadogTraceState;

            let new_state = span.span_context.trace_state().with_measuring(measured);
            span.span_context = SpanContext::new(
                span.span_context.trace_id(),
                span.span_context.span_id(),
                span.span_context.trace_flags(),
                span.span_context.is_remote(),
                new_state,
            );
        }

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

fn find_measured(span: &SpanData) -> Option<bool> {
    span.attributes.iter().find_map(|kv| {
        if kv.key.as_str() == "_dd.measured" {
            match &kv.value {
                opentelemetry::Value::I64(v) => Some(*v != 0),
                opentelemetry::Value::Bool(b) => Some(*b),
                _ => None,
            }
        } else {
            None
        }
    })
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

    fn make_span(kind: SpanKind) -> SpanData {
        make_span_with_attrs(kind, vec![])
    }

    fn make_span_with_attrs(kind: SpanKind, attrs: Vec<KeyValue>) -> SpanData {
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
            name: Cow::Borrowed("test"),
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

    fn make_processor() -> (
        DatadogMeasuredProcessor<CapturingProcessor>,
        CapturingProcessor,
    ) {
        let cap = CapturingProcessor::default();
        let proc = DatadogMeasuredProcessor::new(cap.clone());
        (proc, cap)
    }

    fn measured_attr(span: &SpanData) -> Option<i64> {
        span.attributes.iter().find_map(|kv| {
            if kv.key.as_str() == "_dd.measured" {
                match &kv.value {
                    opentelemetry::Value::I64(v) => Some(*v),
                    _ => None,
                }
            } else {
                None
            }
        })
    }

    // ── Default behaviour ─────────────────────────────────────────────────────

    #[test]
    fn server_span_is_measured() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Server));
        assert_eq!(measured_attr(&cap.captured()[0]), Some(1));
    }

    #[test]
    fn client_span_is_measured() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Client));
        assert_eq!(measured_attr(&cap.captured()[0]), Some(1));
    }

    #[test]
    fn producer_span_is_measured() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Producer));
        assert_eq!(measured_attr(&cap.captured()[0]), Some(1));
    }

    #[test]
    fn consumer_span_is_measured() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Consumer));
        assert_eq!(measured_attr(&cap.captured()[0]), Some(1));
    }

    #[test]
    fn internal_span_is_suppressed() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Internal));
        assert_eq!(measured_attr(&cap.captured()[0]), Some(0));
    }

    // ── Explicit override ─────────────────────────────────────────────────────

    #[test]
    fn explicit_measured_1_on_internal_span_is_preserved() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Internal,
            vec![KeyValue::new("_dd.measured", 1i64)],
        ));
        let spans = cap.captured();
        assert_eq!(measured_attr(&spans[0]), Some(1));
        // Attribute must appear exactly once — the processor must not push a duplicate.
        let count = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == "_dd.measured")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn explicit_measured_0_on_server_span_is_preserved() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Server,
            vec![KeyValue::new("_dd.measured", 0i64)],
        ));
        let spans = cap.captured();
        assert_eq!(measured_attr(&spans[0]), Some(0));
        let count = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == "_dd.measured")
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn explicit_measured_bool_true_on_internal_span_is_preserved() {
        // Instrumentation may set _dd.measured as a bool rather than an i64.
        // find_measured must handle Value::Bool; the bool attribute is left in place
        // and no i64 duplicate is added.
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Internal,
            vec![KeyValue::new("_dd.measured", true)],
        ));
        let spans = cap.captured();
        // The original bool attribute is preserved; no i64 is injected on top.
        let attrs: Vec<_> = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == "_dd.measured")
            .collect();
        assert_eq!(
            attrs.len(),
            1,
            "processor must not add a duplicate attribute"
        );
        assert_eq!(
            attrs[0].value,
            opentelemetry::Value::Bool(true),
            "original bool attribute preserved"
        );
    }

    #[test]
    fn explicit_measured_bool_false_on_server_span_suppresses_measuring() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Server,
            vec![KeyValue::new("_dd.measured", false)],
        ));
        let spans = cap.captured();
        let attrs: Vec<_> = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == "_dd.measured")
            .collect();
        assert_eq!(
            attrs.len(),
            1,
            "original bool attribute preserved; no i64 duplicate added"
        );
        assert_eq!(
            attrs[0].value,
            opentelemetry::Value::Bool(false),
            "original bool attribute preserved"
        );
    }

    // ── TraceState (native msgpack path) ──────────────────────────────────────

    #[cfg(feature = "datadog")]
    #[test]
    fn trace_state_measuring_set_for_non_internal() {
        use opentelemetry_datadog::DatadogTraceState;

        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Server));
        assert!(
            cap.captured()[0]
                .span_context
                .trace_state()
                .measuring_enabled()
        );
    }

    #[cfg(feature = "datadog")]
    #[test]
    fn trace_state_measuring_not_set_for_internal() {
        use opentelemetry_datadog::DatadogTraceState;

        let (proc, cap) = make_processor();
        proc.on_end(make_span(SpanKind::Internal));
        assert!(
            !cap.captured()[0]
                .span_context
                .trace_state()
                .measuring_enabled()
        );
    }

    #[cfg(feature = "datadog")]
    #[test]
    fn trace_state_respects_explicit_measured_1_on_internal() {
        use opentelemetry_datadog::DatadogTraceState;

        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Internal,
            vec![KeyValue::new("_dd.measured", 1i64)],
        ));
        assert!(
            cap.captured()[0]
                .span_context
                .trace_state()
                .measuring_enabled()
        );
    }

    #[cfg(feature = "datadog")]
    #[test]
    fn trace_state_other_entries_preserved() {
        use opentelemetry::trace::SpanContext;
        use opentelemetry_datadog::DatadogTraceState;

        let existing = TraceState::from_key_value([("vendor", "value")]).unwrap();
        let mut span = make_span(SpanKind::Server);
        span.span_context = SpanContext::new(
            span.span_context.trace_id(),
            span.span_context.span_id(),
            span.span_context.trace_flags(),
            span.span_context.is_remote(),
            existing,
        );

        let cap = CapturingProcessor::default();
        let proc = DatadogMeasuredProcessor::new(cap.clone());
        proc.on_end(span);

        let state = cap.captured()[0].span_context.trace_state().clone();
        assert!(state.measuring_enabled());
        assert_eq!(state.get("vendor"), Some("value"));
    }
}
