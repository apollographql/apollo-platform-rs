//! Native Datadog span processor.

use std::collections::HashSet;
use std::fmt::Debug;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry::trace::{SpanContext, TraceFlags};
use opentelemetry_datadog::DatadogTraceState;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor for the native Datadog exporter.
///
/// This processor wraps an inner span processor and sets Datadog-specific
/// values in the trace state before passing spans to the inner processor:
/// - Priority sampling flag based on the span's sampled status
/// - Measuring flag for spans matching the `measured_spans` config
///
/// The native Datadog exporter reads these values from the trace state
/// and encodes them as `_sampling_priority_v1` and `_dd.measured` metrics.
pub struct DatadogNativeSpanProcessor<P> {
    inner: P,
    /// When true, always mark spans as sampled and let the agent decide.
    agent_sampling: bool,
    measured_spans: HashSet<String>,
}

impl<P: Debug> Debug for DatadogNativeSpanProcessor<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatadogNativeSpanProcessor")
            .field("inner", &self.inner)
            .field("agent_sampling", &self.agent_sampling)
            .field("measured_spans", &self.measured_spans)
            .finish()
    }
}

impl<P> DatadogNativeSpanProcessor<P> {
    /// Creates a new native Datadog span processor wrapping the given inner processor.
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

impl<P: SpanProcessor> SpanProcessor for DatadogNativeSpanProcessor<P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        let sc = &span.span_context;
        let should_measure = self.should_measure(&span.name);

        // When agent_sampling is enabled, always mark as sampled and let the agent decide.
        // Otherwise, respect the global sampling decision.
        let (is_sampled, trace_flags) = if self.agent_sampling {
            (true, TraceFlags::SAMPLED)
        } else {
            let sampled = sc.trace_flags().is_sampled();
            (sampled, sc.trace_flags())
        };

        // Build the new trace state with Datadog-specific flags.
        let new_trace_state = sc
            .trace_state()
            .with_priority_sampling(is_sampled)
            .with_measuring(should_measure);

        // Create a new SpanContext with the updated trace state.
        let new_span_context = SpanContext::new(
            sc.trace_id(),
            sc.span_id(),
            trace_flags,
            sc.is_remote(),
            new_trace_state,
        );

        // Create new SpanData with the updated span context.
        let new_span = SpanData {
            span_context: new_span_context,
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
  trace_state:
    m: "1"
    psr: "1"
"#
        );
        let processor = DatadogNativeSpanProcessor::new(snapshot, true, ["http.request"]);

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
  trace_state:
    m: "1"
    psr: "0"
"#
        );
        let processor = DatadogNativeSpanProcessor::new(snapshot, false, ["http.request"]);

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
  trace_state:
    m: "1"
    psr: "1"
  attributes:
    http.method: GET
    http.url: "https://example.com/api"
"#
        );
        let processor = DatadogNativeSpanProcessor::new(snapshot, true, ["http.request"]);

        // Existing attributes should be preserved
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
  trace_state:
    m: "0"
    psr: "1"
"#
        );
        let processor = DatadogNativeSpanProcessor::new(snapshot, true, ["http.request"]);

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
  trace_state:
    m: "1"
    psr: "1"
  attributes:
    http.method: POST
    http.status_code: "200"
"#
        );
        let processor = DatadogNativeSpanProcessor::new(snapshot, true, ["http.request"]);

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
