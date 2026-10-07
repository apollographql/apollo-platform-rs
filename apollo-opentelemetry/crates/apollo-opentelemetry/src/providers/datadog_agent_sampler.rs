//! Datadog agent sampling sampler wrapper.

use opentelemetry::trace::{Link, SpanKind, TraceContextExt, TraceId};
use opentelemetry::{Context, KeyValue};
use opentelemetry_sdk::trace::{Sampler, SamplingDecision, SamplingResult, ShouldSample};

use crate::datadog_tags::{
    DECISION_MAKER, SAMPLING_PRIORITY_V1, sampling_priority, with_sampling_priority,
};

/// Datadog sampling-mechanism value for a decision made by the configured sampler.
const DEFAULT_MECHANISM: &str = "-0";

/// Datadog priority for a trace the sampler keeps.
const AUTO_KEEP: i64 = 1;
/// Datadog priority for a trace the sampler drops.
const AUTO_REJECT: i64 = 0;

/// Sampler that tags every span with a Datadog sampling priority while leaving the sampled flag to
/// the configured sampler.
///
/// The two decisions are kept apart so each kind of exporter sees the stream it should:
///
/// - The **sampled flag** always comes from the configured sampler. Spans it keeps are
///   `RecordAndSample`. Spans it drops are `RecordOnly`, so they still reach a local Datadog
///   agent's processor, which needs every span to compute APM metrics.
///   [`DatadogFilteringProcessor`] removes them before they reach other exporters, which therefore
///   receive exactly the configured rate. Without a local agent nothing consumes them, so
///   [`dropping_unsampled`](Self::dropping_unsampled) drops them instead.
/// - The **Datadog priority** (`_sampling_priority_v1` and the `psr` trace-state entry) tells the
///   agent which traces to keep. An inbound priority from the parent is preserved unchanged.
///   Otherwise it follows the configured sampler's decision.
///
/// [`DatadogFilteringProcessor`]: crate::processors::trace::DatadogFilteringProcessor
#[derive(Debug, Clone)]
pub(crate) struct DatadogAgentSampler {
    inner: Sampler,
    record_unsampled: bool,
}

impl DatadogAgentSampler {
    pub(crate) fn new(inner: Sampler) -> Self {
        Self {
            inner,
            record_unsampled: true,
        }
    }

    /// Drops the spans the configured sampler rejects instead of recording them, for when no
    /// local Datadog agent needs the full stream. They still carry their Datadog priority in the
    /// trace state, so downstream services see the decision.
    pub(crate) fn dropping_unsampled(mut self) -> Self {
        self.record_unsampled = false;
        self
    }
}

impl std::fmt::Display for DatadogAgentSampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sampler does not implement Display; use its Debug representation.
        write!(f, "DatadogAgentSampler({:?})", self.inner)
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
        let sampled = self
            .inner
            .should_sample(parent_context, trace_id, name, span_kind, attributes, links)
            .decision
            != SamplingDecision::Drop;

        // Child spans inherit the parent's trace state, Datadog priority included.
        let parent_state = parent_context
            .map(|cx| cx.span().span_context().clone())
            .filter(|sc| sc.is_valid())
            .map(|sc| sc.trace_state().clone())
            .unwrap_or_default();

        // A priority already in the trace state, set by this sampler for a local parent or
        // extracted from a remote Datadog service, is preserved so the decision stays consistent
        // throughout the trace. The service that made it owns the decision, so no decision maker
        // is claimed for it.
        let (priority, decision_maker) = match sampling_priority(&parent_state) {
            Some(priority) => (priority, None),
            None => (
                if sampled { AUTO_KEEP } else { AUTO_REJECT },
                Some(DEFAULT_MECHANISM),
            ),
        };

        let mut result_attributes = vec![KeyValue::new(SAMPLING_PRIORITY_V1, priority)];
        // _dd.p.dm attributes kept traces to the mechanism that kept them; Datadog only records
        // it for keep decisions made by this service.
        if priority > 0
            && let Some(mechanism) = decision_maker
        {
            result_attributes.push(KeyValue::new(DECISION_MAKER, mechanism));
        }
        SamplingResult {
            decision: if sampled {
                SamplingDecision::RecordAndSample
            } else if self.record_unsampled {
                SamplingDecision::RecordOnly
            } else {
                SamplingDecision::Drop
            },
            attributes: result_attributes,
            trace_state: with_sampling_priority(&parent_state, priority),
        }
    }
}

#[cfg(test)]
mod tests {
    use opentelemetry::Context;
    use opentelemetry::trace::{
        SpanContext, SpanId, SpanKind, TraceContextExt, TraceFlags, TraceId, TraceState,
    };
    use opentelemetry_sdk::testing::trace::TestSpan;
    use opentelemetry_sdk::trace::{Sampler, SamplingDecision};

    use super::*;

    const TRACE_ID: &str = "0102030405060708090a0b0c0d0e0f10";

    fn sample(sampler: &DatadogAgentSampler, parent: Option<&Context>) -> SamplingResult {
        sampler.should_sample(
            parent,
            TraceId::from_hex(TRACE_ID).unwrap(),
            "test-span",
            &SpanKind::Server,
            &[],
            &[],
        )
    }

    fn remote_parent(trace_state: TraceState) -> Context {
        Context::current().with_remote_span_context(SpanContext::new(
            TraceId::from_hex(TRACE_ID).unwrap(),
            SpanId::from_hex("0102030405060708").unwrap(),
            TraceFlags::SAMPLED,
            true,
            trace_state,
        ))
    }

    fn parent_with_priority(priority: i64) -> Context {
        remote_parent(with_sampling_priority(&TraceState::default(), priority))
    }

    fn attribute<'a>(result: &'a SamplingResult, key: &str) -> Option<&'a opentelemetry::Value> {
        result
            .attributes
            .iter()
            .find(|kv| kv.key.as_str() == key)
            .map(|kv| &kv.value)
    }

    fn priority_attribute(result: &SamplingResult) -> Option<i64> {
        match attribute(result, SAMPLING_PRIORITY_V1)? {
            opentelemetry::Value::I64(v) => Some(*v),
            other => panic!("unexpected priority value {other:?}"),
        }
    }

    fn decision_maker(result: &SamplingResult) -> Option<String> {
        attribute(result, DECISION_MAKER).map(|v| v.as_str().into_owned())
    }

    // ── Fresh traces: the configured sampler decides both ─────────────────────

    #[test]
    fn kept_trace_is_sampled_with_auto_keep_priority() {
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOn), None);
        assert_eq!(result.decision, SamplingDecision::RecordAndSample);
        assert_eq!(priority_attribute(&result), Some(AUTO_KEEP));
        assert_eq!(sampling_priority(&result.trace_state), Some(AUTO_KEEP));
    }

    #[test]
    fn dropped_trace_is_recorded_with_auto_reject_priority() {
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOff), None);
        assert_eq!(
            result.decision,
            SamplingDecision::RecordOnly,
            "dropped spans must still reach the Datadog processors"
        );
        assert_eq!(priority_attribute(&result), Some(AUTO_REJECT));
        assert_eq!(sampling_priority(&result.trace_state), Some(AUTO_REJECT));
    }

    #[test]
    fn dropping_unsampled_drops_with_auto_reject_priority() {
        let sampler = DatadogAgentSampler::new(Sampler::AlwaysOff).dropping_unsampled();
        let result = sample(&sampler, None);
        assert_eq!(result.decision, SamplingDecision::Drop);
        assert_eq!(
            sampling_priority(&result.trace_state),
            Some(AUTO_REJECT),
            "the propagator still needs the priority for downstream services"
        );
        let kept = sample(
            &DatadogAgentSampler::new(Sampler::AlwaysOn).dropping_unsampled(),
            None,
        );
        assert_eq!(kept.decision, SamplingDecision::RecordAndSample);
        assert_eq!(priority_attribute(&kept), Some(AUTO_KEEP));
    }

    #[test]
    fn parent_without_priority_gets_a_fresh_decision() {
        let parent = Context::current().with_span(TestSpan(SpanContext::new(
            TraceId::from_hex(TRACE_ID).unwrap(),
            SpanId::from_hex("0102030405060708").unwrap(),
            TraceFlags::SAMPLED,
            false,
            TraceState::default(),
        )));
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOff), Some(&parent));
        assert_eq!(priority_attribute(&result), Some(AUTO_REJECT));
    }

    // ── Inbound priority: Datadog priority only ───────────────────────────────

    /// An upstream Datadog service asked to keep the trace, but the configured sampler drops it:
    /// Datadog keeps the trace while every other exporter still sees the configured rate.
    #[test]
    fn inbound_keep_sets_the_priority_but_not_the_sampled_flag() {
        let parent = parent_with_priority(2);
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOff), Some(&parent));
        assert_eq!(result.decision, SamplingDecision::RecordOnly);
        assert_eq!(priority_attribute(&result), Some(2));
        assert_eq!(sampling_priority(&result.trace_state), Some(2));
    }

    #[test]
    fn inbound_reject_sets_the_priority_but_not_the_sampled_flag() {
        let parent = parent_with_priority(-1);
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOn), Some(&parent));
        assert_eq!(result.decision, SamplingDecision::RecordAndSample);
        assert_eq!(priority_attribute(&result), Some(-1));
    }

    #[test]
    fn preserves_the_parent_trace_state() {
        let parent = remote_parent(TraceState::from_key_value([("vendor", "value")]).unwrap());
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOn), Some(&parent));
        assert_eq!(
            result.trace_state.get("vendor"),
            Some("value"),
            "other vendors' trace-state entries must propagate unchanged"
        );
        assert_eq!(sampling_priority(&result.trace_state), Some(AUTO_KEEP));
    }

    // ── Decision maker tag ────────────────────────────────────────────────────

    #[test]
    fn kept_local_decision_claims_the_default_mechanism() {
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOn), None);
        assert_eq!(decision_maker(&result).as_deref(), Some(DEFAULT_MECHANISM));
    }

    #[test]
    fn dropped_span_carries_no_decision_maker() {
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOff), None);
        assert_eq!(decision_maker(&result), None);
    }

    #[test]
    fn inbound_priority_carries_no_decision_maker() {
        let parent = parent_with_priority(AUTO_KEEP);
        let result = sample(&DatadogAgentSampler::new(Sampler::AlwaysOn), Some(&parent));
        assert_eq!(
            decision_maker(&result),
            None,
            "the upstream service made the decision, so this service must not claim it"
        );
    }
}
