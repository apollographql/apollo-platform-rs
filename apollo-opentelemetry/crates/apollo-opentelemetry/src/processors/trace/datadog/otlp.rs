//! OTLP Datadog span processor.

use std::collections::HashSet;
use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::trace::{SpanContext, TraceFlags, TraceState};
use opentelemetry::{Context, KeyValue};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

use super::{DD_MEASURED_ATTRIBUTE, DD_SAMPLING_PRIORITY_ATTRIBUTE};

/// Span processor for sending traces to Datadog via OTLP.
///
/// This processor wraps an inner span processor and attaches Datadog-specific
/// values as span attributes before passing spans to the inner processor:
/// - `_dd.sampling_priority` - 1 for sampled, 0 for not sampled
/// - `_dd.measured` - true for spans that should generate APM metrics
///
/// The Datadog backend reads these attributes from OTLP spans.
pub struct DatadogOtlpSpanProcessor<P> {
    inner: P,
    /// When true, always mark spans as sampled and let the agent decide.
    agent_sampling: bool,
    measured_spans: HashSet<String>,
}

impl<P: Debug> Debug for DatadogOtlpSpanProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogOtlpSpanProcessor")
            .field("inner", &self.inner)
            .field("agent_sampling", &self.agent_sampling)
            .field("measured_spans", &self.measured_spans)
            .finish()
    }
}

impl<P> DatadogOtlpSpanProcessor<P> {
    /// Creates a new OTLP Datadog span processor wrapping the given inner processor.
    pub fn new(
        inner: P,
        agent_sampling: bool,
        measured_spans: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            inner,
            agent_sampling,
            measured_spans: measured_spans.into_iter().map(Into::into).collect(),
        }
    }

    fn should_measure(&self, span_name: &str) -> bool {
        self.measured_spans.contains(span_name)
    }
}

impl<P: SpanProcessor> SpanProcessor for DatadogOtlpSpanProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        let sc = &span.span_context;

        // When agent_sampling is enabled, always mark as sampled and let the agent decide.
        // Otherwise, respect the global sampling decision.
        let (sampling_priority, trace_flags) = if self.agent_sampling {
            (1i64, TraceFlags::SAMPLED)
        } else {
            let sampled = sc.trace_flags().is_sampled();
            (if sampled { 1i64 } else { 0i64 }, sc.trace_flags())
        };

        // Create a new SpanContext with the appropriate trace flags.
        let new_span_context = SpanContext::new(
            sc.trace_id(),
            sc.span_id(),
            trace_flags,
            sc.is_remote(),
            TraceState::NONE,
        );

        // Add Datadog attributes to the span.
        let mut attributes = span.attributes;
        attributes.push(KeyValue::new(
            DD_SAMPLING_PRIORITY_ATTRIBUTE,
            sampling_priority,
        ));

        if self.should_measure(&span.name) {
            attributes.push(KeyValue::new(DD_MEASURED_ATTRIBUTE, true));
        }

        // Create new SpanData with the updated span context and attributes.
        let new_span = SpanData {
            span_context: new_span_context,
            attributes,
            ..span
        };

        self.inner.on_end(new_span);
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
    use super::*;
    use apollo_opentelemetry_test::{SpanId, assert_inline_trace_snapshot, span_data};

    #[test]
    fn agent_sampling_sets_sampled_flag() {
        let snapshot = assert_inline_trace_snapshot!(
            r#"
- name: http.request
  span_kind: Internal
  is_sampled: true
  attributes:
    _dd.measured: "true"
    _dd.sampling_priority: "1"
"#
        );
        let processor = DatadogOtlpSpanProcessor::new(snapshot, true, ["http.request"]);

        // Even though the original span is not sampled, agent_sampling=true should set it
        processor.on_end(span_data!("http.request", not_sampled));
    }

    #[test]
    fn respects_sampling_when_agent_sampling_disabled() {
        let snapshot = assert_inline_trace_snapshot!(
            r#"
- name: http.request
  span_kind: Internal
  is_sampled: false
  attributes:
    _dd.measured: "true"
    _dd.sampling_priority: "0"
"#
        );
        let processor = DatadogOtlpSpanProcessor::new(snapshot, false, ["http.request"]);

        // Original span is not sampled, agent_sampling=false should preserve that
        processor.on_end(span_data!("http.request", not_sampled));
    }

    #[test]
    fn measured_span_with_attributes() {
        let snapshot = assert_inline_trace_snapshot!(
            r#"
- name: http.request
  span_kind: Internal
  is_sampled: true
  attributes:
    _dd.measured: "true"
    _dd.sampling_priority: "1"
    http.method: GET
    http.url: "https://example.com/api"
"#
        );
        let processor = DatadogOtlpSpanProcessor::new(snapshot, true, ["http.request"]);

        // DD attributes should be added alongside existing attributes
        processor.on_end(span_data!(
            "http.request",
            sampled,
            "http.method" => "GET",
            "http.url" => "https://example.com/api"
        ));
    }

    #[test]
    fn non_measured_span_with_parent() {
        let snapshot = assert_inline_trace_snapshot!(
            r#"
- name: db.query
  span_kind: Internal
  has_parent: true
  is_sampled: true
  attributes:
    _dd.sampling_priority: "1"
"#
        );
        let processor = DatadogOtlpSpanProcessor::new(snapshot, true, ["http.request"]);

        let parent_id = SpanId::from_bytes([0, 0, 0, 0, 0, 0, 0, 2]);
        processor.on_end(span_data!("db.query", sampled, parent: parent_id));
    }

    #[test]
    fn span_with_all_options() {
        let snapshot = assert_inline_trace_snapshot!(
            r#"
- name: http.request
  span_kind: Internal
  has_parent: true
  is_sampled: true
  attributes:
    _dd.measured: "true"
    _dd.sampling_priority: "1"
    http.method: POST
    http.status_code: "200"
"#
        );
        let processor = DatadogOtlpSpanProcessor::new(snapshot, true, ["http.request"]);

        let parent_id = SpanId::from_bytes([0, 0, 0, 0, 0, 0, 0, 3]);
        processor.on_end(span_data!(
            "http.request",
            sampled,
            "http.method" => "POST",
            "http.status_code" => 200,
            parent: parent_id
        ));
    }
}
