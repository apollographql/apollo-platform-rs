//! Datadog APM measuring processor.
//!
//! Sets `_dd.measured` on spans so the Datadog agent computes RED metrics
//! (requests, errors, duration) for them.

use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::trace::SpanKind;
use opentelemetry::{Context, KeyValue, Value};

use crate::datadog_tags::{DD_MEASURED, span_attr};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that controls Datadog APM metric generation via `_dd.measured`.
///
/// By default, non-[`SpanKind::Internal`] spans are marked measured (`_dd.measured: 1`)
/// and Internal spans are suppressed (`_dd.measured: 0`). To measure a specific Internal
/// span, set `_dd.measured: 1` (or `true`) on it directly in instrumentation; this processor
/// honours the explicit value and writes it as the `0`/`1` integer Datadog reads as a metric.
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
        let measured = find_measured(&span).unwrap_or(span.span_kind != SpanKind::Internal);
        span.attributes.retain(|kv| kv.key.as_str() != DD_MEASURED);
        span.attributes
            .push(KeyValue::new(DD_MEASURED, i64::from(measured)));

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
    match span_attr(span, DD_MEASURED)? {
        Value::I64(v) => Some(*v != 0),
        Value::Bool(b) => Some(*b),
        _ => None,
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
        match span_attr(span, DD_MEASURED)? {
            Value::I64(v) => Some(*v),
            _ => None,
        }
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
            vec![KeyValue::new(DD_MEASURED, 1i64)],
        ));
        let spans = cap.captured();
        assert_eq!(measured_attr(&spans[0]), Some(1));
        // Attribute must appear exactly once — the processor must not push a duplicate.
        let count = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == DD_MEASURED)
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn explicit_measured_0_on_server_span_is_preserved() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Server,
            vec![KeyValue::new(DD_MEASURED, 0i64)],
        ));
        let spans = cap.captured();
        assert_eq!(measured_attr(&spans[0]), Some(0));
        let count = spans[0]
            .attributes
            .iter()
            .filter(|kv| kv.key.as_str() == DD_MEASURED)
            .count();
        assert_eq!(count, 1);
    }

    /// Datadog reads `_dd.measured` as a metric, and only numeric attributes become metrics.
    #[test]
    fn explicit_measured_bool_is_written_as_an_integer() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span_with_attrs(
            SpanKind::Internal,
            vec![KeyValue::new(DD_MEASURED, true)],
        ));
        proc.on_end(make_span_with_attrs(
            SpanKind::Server,
            vec![KeyValue::new(DD_MEASURED, false)],
        ));
        let spans = cap.captured();
        for (span, expected) in spans.iter().zip([1, 0]) {
            let values: Vec<_> = span
                .attributes
                .iter()
                .filter(|kv| kv.key.as_str() == DD_MEASURED)
                .map(|kv| kv.value.clone())
                .collect();
            assert_eq!(values, vec![Value::I64(expected)]);
        }
    }

    #[test]
    fn debug_names_itself_and_its_inner_processor() {
        let cap = CapturingProcessor::default();
        let proc = DatadogMeasuredProcessor::new(cap);
        let rendered = format!("{proc:?}");
        assert!(
            rendered.starts_with("DatadogMeasuredProcessor"),
            "got {rendered}"
        );
        assert!(rendered.contains("CapturingProcessor"), "got {rendered}");
    }
}
