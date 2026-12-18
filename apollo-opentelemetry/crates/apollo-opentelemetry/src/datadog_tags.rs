//! Datadog tag names, the sampling-priority trace-state entry, and span attribute lookup.

use opentelemetry::Value;
use opentelemetry::trace::TraceState;
use opentelemetry_sdk::trace::SpanData;

/// Marks a span for Datadog APM RED metric computation.
pub(crate) const DD_MEASURED: &str = "_dd.measured";

/// Carries the keep-or-drop decision the Datadog agent applies to a trace.
pub(crate) const SAMPLING_PRIORITY_V1: &str = "_sampling_priority_v1";

/// Names the sampling mechanism that kept a trace, as a negative-prefixed
/// mechanism number (e.g. `-0` default).
pub(crate) const DECISION_MAKER: &str = "_dd.p.dm";

/// Trace-state key carrying the trace's Datadog sampling priority from the sampler to child
/// spans.
pub(crate) const TRACE_STATE_PRIORITY: &str = "psr";

/// Returns the Datadog sampling priority recorded in `state`, or `None` when no Datadog decision
/// has been made for the trace yet.
///
/// Priorities follow Datadog's scale: `-1` user reject, `0` auto reject, `1` auto keep and `2`
/// user keep. Positive values keep the trace.
pub(crate) fn sampling_priority(state: &TraceState) -> Option<i64> {
    state.get(TRACE_STATE_PRIORITY)?.parse().ok()
}

/// Returns `state` with `priority` recorded, preserving its other entries.
pub(crate) fn with_sampling_priority(state: &TraceState, priority: i64) -> TraceState {
    // An integer is always a valid trace-state value, so insertion cannot fail.
    state
        .insert(TRACE_STATE_PRIORITY, priority.to_string())
        .unwrap_or_else(|_| state.clone())
}

/// Returns the value of `key` among `span`'s attributes.
pub(crate) fn span_attr<'a>(span: &'a SpanData, key: &str) -> Option<&'a Value> {
    span.attributes
        .iter()
        .find(|kv| kv.key.as_str() == key)
        .map(|kv| &kv.value)
}
