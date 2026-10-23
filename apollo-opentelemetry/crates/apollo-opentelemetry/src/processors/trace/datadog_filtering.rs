//! Datadog filtering processor.

use opentelemetry_sdk::trace::SpanData;

use super::span_edit::{SpanEdit, SpanEditProcessor};

/// Span processor that passes only sampled spans to the wrapped processor.
///
/// When a local Datadog agent is configured, spans the configured sampler rejected are still
/// recorded for it. Every other processor is wrapped with this, so its exporter receives only the
/// spans the configured sampler kept.
pub(crate) type DatadogFilteringProcessor<P> = SpanEditProcessor<KeepSampled, P>;

/// Drops unsampled spans for [`DatadogFilteringProcessor`].
pub(crate) struct KeepSampled;

impl SpanEdit for KeepSampled {
    const NAME: &'static str = "DatadogFilteringProcessor";

    fn edit(span: SpanData) -> Option<SpanData> {
        span.span_context.is_sampled().then_some(span)
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::time::SystemTime;

    use opentelemetry::trace::{SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId};

    use opentelemetry_sdk::trace::SpanProcessor;

    use super::super::test_helpers::CapturingProcessor;
    use super::*;

    fn make_span(sampled: bool) -> SpanData {
        let flags = if sampled {
            TraceFlags::SAMPLED
        } else {
            TraceFlags::default()
        };
        SpanData {
            span_context: SpanContext::new(
                TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
                SpanId::from_hex("0102030405060708").unwrap(),
                flags,
                false,
                Default::default(),
            ),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            name: Cow::Borrowed("test"),
            span_kind: SpanKind::Server,
            start_time: SystemTime::now(),
            end_time: SystemTime::now(),
            attributes: vec![],
            dropped_attributes_count: 0,
            events: opentelemetry_sdk::trace::SpanEvents::default(),
            links: opentelemetry_sdk::trace::SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: opentelemetry::InstrumentationScope::builder("test-lib").build(),
        }
    }

    fn make_processor() -> (
        DatadogFilteringProcessor<CapturingProcessor>,
        CapturingProcessor,
    ) {
        let cap = CapturingProcessor::default();
        let proc = DatadogFilteringProcessor::new(cap.clone());
        (proc, cap)
    }

    #[test]
    fn passes_sampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 1);
    }

    #[test]
    fn drops_unsampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(false));
        assert_eq!(cap.captured().len(), 0);
    }

    #[test]
    fn passes_multiple_sampled_spans() {
        let (proc, cap) = make_processor();
        proc.on_end(make_span(true));
        proc.on_end(make_span(true));
        proc.on_end(make_span(false));
        proc.on_end(make_span(true));
        assert_eq!(cap.captured().len(), 3);
    }
}
