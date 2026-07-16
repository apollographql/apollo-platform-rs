//! Datadog agent sampling sampler wrapper.

use std::sync::Arc;

use opentelemetry::trace::{Link, SpanKind, TraceContextExt, TraceId, TraceState};
use opentelemetry::{Context, KeyValue};
use opentelemetry_datadog::DatadogTraceState;
use opentelemetry_sdk::trace::{Sampler, SamplingDecision, SamplingResult, ShouldSample};

use crate::providers::rate_table::RateTable;

/// Sampler that ensures every span reaches the Datadog agent while non-Datadog exporters
/// receive only the spans the base sampler keeps.
///
/// Spans the base sampler keeps are recorded and sampled (`RecordAndSample`); spans it drops are
/// recorded but not sampled (`RecordOnly`). [`DatadogFilteringProcessor`] wrapping non-Datadog
/// processors discards the unsampled spans before they reach those exporters.
///
/// `_sampling_priority_v1` is set on every span so the agent computes APM metrics for the full
/// trace stream regardless of the sampling decision.
///
/// Inbound Datadog priority from a remote parent is preserved without re-sampling.
///
/// When a [`RateTable`] is provided, per-service rates returned by the Datadog agent override the
/// base sampler for fresh traces. The base sampler is used as a fallback when the table is empty
/// or its rates have expired.
///
/// [`DatadogFilteringProcessor`]: crate::processors::trace::DatadogFilteringProcessor
#[derive(Debug, Clone)]
pub(crate) struct DatadogAgentSampler {
    inner: Sampler,
    // When present, per-service rates from the agent take precedence over the base sampler for
    // fresh (root-level) traces.
    rate_table: Option<Arc<RateTable>>,
    // Looked up in rate_table. Should match the service.name on the tracer provider's resource.
    service_name: String,
}

impl DatadogAgentSampler {
    pub(crate) fn new(inner: Sampler) -> Self {
        Self {
            inner,
            rate_table: None,
            service_name: String::new(),
        }
    }

    pub(crate) fn with_rate_feedback(mut self, table: Arc<RateTable>, service: &str) -> Self {
        self.rate_table = Some(table);
        self.service_name = service.to_string();
        self
    }
}

impl std::fmt::Display for DatadogAgentSampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sampler does not implement Display; use its Debug representation.
        write!(f, "DatadogAgentSampler({:?})", self.inner)
    }
}

// Deterministic keep/drop decision from trace_id and a target rate.
// Uses the same upper-64-bit comparison as the SDK's TraceIdRatioBased sampler so decisions are
// consistent across services sharing the same rate.
fn sample_by_rate(trace_id: TraceId, rate: f64) -> bool {
    if rate >= 1.0 {
        return true;
    }
    if rate <= 0.0 {
        return false;
    }
    let bytes = trace_id.to_bytes();
    let upper = u64::from_be_bytes(bytes[..8].try_into().unwrap());
    let threshold = (rate * u64::MAX as f64) as u64;
    upper <= threshold
}

impl DatadogAgentSampler {
    fn base_sampled(
        &self,
        parent_context: Option<&Context>,
        trace_id: TraceId,
        name: &str,
        span_kind: &SpanKind,
        attributes: &[KeyValue],
        links: &[Link],
    ) -> bool {
        let base =
            self.inner
                .should_sample(parent_context, trace_id, name, span_kind, attributes, links);
        base.decision != SamplingDecision::Drop
    }
}

impl ShouldSample for DatadogAgentSampler {
    fn should_sample(
        &self,
        parent_context: Option<&Context>,
        trace_id: TraceId,
        name: &str,
        span_kind: &SpanKind,
        attributes: &[KeyValue],
        links: &[Link],
    ) -> SamplingResult {
        // If the parent already has `psr` in its trace state — either set by our sampler for a
        // local parent span, or propagated from a remote Datadog service — preserve it without
        // re-sampling so the priority stays consistent throughout the trace.
        let parent_sc = parent_context.map(|cx| cx.span().span_context().clone());
        let inbound_priority = parent_sc
            .as_ref()
            .filter(|sc| sc.is_valid() && sc.trace_state().get("psr").is_some())
            .map(|sc| sc.trace_state().priority_sampling_enabled());

        let (sampled, trace_state) = match inbound_priority {
            Some(priority) => {
                // Propagate only psr; other trace-state keys are managed independently.
                let ts = TraceState::default().with_priority_sampling(priority);
                (priority, ts)
            }
            None => {
                // No Datadog priority yet — check the rate table first, then fall back to the
                // base sampler.
                let sampled = if let Some(table) = &self.rate_table {
                    table
                        .rate_for_service(&self.service_name)
                        .map(|rate| sample_by_rate(trace_id, rate))
                        // Table is empty or expired — use the base sampler.
                        .unwrap_or_else(|| {
                            self.base_sampled(
                                parent_context,
                                trace_id,
                                name,
                                span_kind,
                                attributes,
                                links,
                            )
                        })
                } else {
                    self.base_sampled(parent_context, trace_id, name, span_kind, attributes, links)
                };
                let ts = TraceState::default().with_priority_sampling(sampled);
                (sampled, ts)
            }
        };

        // Record every span so the agent sees the full stream. Unsampled spans are RecordOnly so
        // they reach the Datadog exporter's on_end but are filtered out by
        // DatadogFilteringProcessor before reaching non-Datadog exporters.
        // _sampling_priority_v1 tells the agent which spans the application considered sampled.
        let priority_value = if sampled { 1i64 } else { 0i64 };
        SamplingResult {
            decision: if sampled {
                SamplingDecision::RecordAndSample
            } else {
                SamplingDecision::RecordOnly
            },
            // Set _sampling_priority_v1 as an attribute for OTLP exporters; the native msgpack
            // encoder reads the same value from the trace state via priority_sampling_enabled().
            attributes: vec![KeyValue::new("_sampling_priority_v1", priority_value)],
            trace_state,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use opentelemetry::Context;
    use opentelemetry::trace::{
        SpanContext, SpanId, SpanKind, TraceContextExt, TraceFlags, TraceId, TraceState,
    };
    use opentelemetry_datadog::DatadogTraceState;
    use opentelemetry_sdk::testing::trace::TestSpan;
    use opentelemetry_sdk::trace::{Sampler, SamplingDecision};

    use crate::providers::rate_table::RateTable;

    use super::*;

    fn get_priority(result: &SamplingResult) -> Option<i64> {
        result.attributes.iter().find_map(|kv| {
            if kv.key.as_str() == "_sampling_priority_v1" {
                match &kv.value {
                    opentelemetry::Value::I64(v) => Some(*v),
                    _ => panic!("wrong value type"),
                }
            } else {
                None
            }
        })
    }

    fn make_context_with_psr(sampled: bool) -> Context {
        let ts = TraceState::default().with_priority_sampling(sampled);
        let sc = SpanContext::new(
            TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
            SpanId::from_hex("0102030405060708").unwrap(),
            TraceFlags::SAMPLED,
            true,
            ts,
        );
        Context::current().with_remote_span_context(sc)
    }

    fn sample(sampler: &DatadogAgentSampler, parent: Option<&Context>) -> SamplingResult {
        sampler.should_sample(
            parent,
            TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
            "test-span",
            &SpanKind::Server,
            &[],
            &[],
        )
    }

    // ── Always records ────────────────────────────────────────────────────────

    #[test]
    fn always_returns_record_and_sample_when_base_keeps() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOn);
        let result = sample(&sampler, None);
        assert_eq!(result.decision, SamplingDecision::RecordAndSample);
    }

    #[test]
    fn returns_record_only_when_base_drops() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff);
        let result = sample(&sampler, None);
        assert_eq!(result.decision, SamplingDecision::RecordOnly);
    }

    // ── Priority tag ──────────────────────────────────────────────────────────

    #[test]
    fn sets_priority_1_when_base_sampler_keeps() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOn);
        let result = sample(&sampler, None);
        assert_eq!(get_priority(&result), Some(1));
    }

    #[test]
    fn sets_priority_0_when_base_sampler_drops() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff);
        let result = sample(&sampler, None);
        assert_eq!(get_priority(&result), Some(0));
    }

    // ── TraceState psr key ────────────────────────────────────────────────────

    #[test]
    fn sets_psr_true_when_base_keeps() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOn);
        let result = sample(&sampler, None);
        assert!(result.trace_state.priority_sampling_enabled());
    }

    #[test]
    fn sets_psr_false_when_base_drops() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff);
        let result = sample(&sampler, None);
        assert!(!result.trace_state.priority_sampling_enabled());
    }

    // ── Inbound priority preservation ─────────────────────────────────────────

    #[test]
    fn preserves_inbound_psr_true_without_resampling() {
        // Base sampler is AlwaysOff, but inbound context says keep → keep.
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff);
        let parent = make_context_with_psr(true);
        let result = sample(&sampler, Some(&parent));
        assert!(result.trace_state.priority_sampling_enabled());
        assert_eq!(get_priority(&result), Some(1));
    }

    #[test]
    fn preserves_inbound_psr_false_without_resampling() {
        // Base sampler is AlwaysOn, but inbound context says drop → drop.
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOn);
        let parent = make_context_with_psr(false);
        let result = sample(&sampler, Some(&parent));
        assert_eq!(result.decision, SamplingDecision::RecordOnly);
        assert!(!result.trace_state.priority_sampling_enabled());
        assert_eq!(get_priority(&result), Some(0));
    }

    #[test]
    fn samples_fresh_when_parent_has_no_psr() {
        // Parent context exists but has no psr → base sampler decides.
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff);
        let parent = Context::current().with_span(TestSpan(SpanContext::new(
            TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap(),
            SpanId::from_hex("0102030405060708").unwrap(),
            TraceFlags::SAMPLED,
            false,
            TraceState::default(), // no psr
        )));
        let result = sample(&sampler, Some(&parent));
        assert!(!result.trace_state.priority_sampling_enabled());
    }

    // ── Rate table ────────────────────────────────────────────────────────────

    #[test]
    fn rate_table_rate_1_always_samples() {
        let table = Arc::new(RateTable::new());
        let mut rates = std::collections::HashMap::new();
        rates.insert("service:myapp,env:".to_string(), 1.0);
        table.update(rates);

        let sampler =
            DatadogAgentSampler::new(Sampler::AlwaysOff).with_rate_feedback(table, "myapp");
        let result = sample(&sampler, None);
        assert!(result.trace_state.priority_sampling_enabled());
        assert_eq!(get_priority(&result), Some(1));
    }

    #[test]
    fn rate_table_rate_0_never_samples() {
        let table = Arc::new(RateTable::new());
        let mut rates = std::collections::HashMap::new();
        rates.insert("service:myapp,env:".to_string(), 0.0);
        table.update(rates);

        let sampler =
            DatadogAgentSampler::new(Sampler::AlwaysOn).with_rate_feedback(table, "myapp");
        let result = sample(&sampler, None);
        assert!(!result.trace_state.priority_sampling_enabled());
    }

    #[test]
    fn falls_back_to_base_sampler_when_rate_table_empty() {
        let table = Arc::new(RateTable::new()); // no rates

        let sampler =
            DatadogAgentSampler::new(Sampler::AlwaysOn).with_rate_feedback(table, "myapp");
        let result = sample(&sampler, None);
        // AlwaysOn → psr=true
        assert!(result.trace_state.priority_sampling_enabled());
    }

    // ── sample_by_rate ────────────────────────────────────────────────────────

    #[test]
    fn sample_by_rate_full_rate_always_true() {
        let id = TraceId::from_hex("0000000000000000ffffffffffffffff").unwrap();
        assert!(sample_by_rate(id, 1.0));
    }

    #[test]
    fn sample_by_rate_zero_rate_always_false() {
        let id = TraceId::from_hex("0000000000000000ffffffffffffffff").unwrap();
        assert!(!sample_by_rate(id, 0.0));
    }

    #[test]
    fn sample_by_rate_deterministic() {
        let id = TraceId::from_hex("0102030405060708090a0b0c0d0e0f10").unwrap();
        let r1 = sample_by_rate(id, 0.5);
        let r2 = sample_by_rate(id, 0.5);
        assert_eq!(r1, r2);
    }
}
