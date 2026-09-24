//! Recording the decisions of one request to [`RateLimitLayer`]: a count on its mode's counter
//! and an `apollo.qos.rate_limit` span for each checked limit or failed list.
//!
//! [`RateLimitLayer`]: crate::rate_limit::layer::RateLimitLayer

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::Context;
use opentelemetry::KeyValue;
use opentelemetry::global::BoxedTracer;
use opentelemetry::trace::Span as _;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::Status;
use opentelemetry::trace::Tracer as _;
use std::error::Error;
use std::sync::Arc;
use std::time::SystemTime;

use super::ERROR_TYPE_ATTR;
use super::decision;
use super::decision::DecisionCounter;
use crate::rate_limit::config::Mode;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::evaluate::Outcome;

const SPAN_NAME: &str = "apollo.qos.rate_limit";
const MODE_ATTR: &str = "apollo.qos.rate_limit.mode";
const NAME_ATTR: &str = "apollo.qos.rate_limit.name";
const REJECTION_KIND_ATTR: &str = "apollo.qos.rate_limit.rejection_kind";
const LIMIT_ATTR: &str = "apollo.qos.rate_limit.limit";
const PERIOD_ATTR: &str = "apollo.qos.rate_limit.period";
const REMAINING_ATTR: &str = "apollo.qos.rate_limit.remaining";
const RESET_AFTER_ATTR: &str = "apollo.qos.rate_limit.reset_after";

/// The instruments a layer records its decisions with. Clones share them.
#[derive(Clone)]
pub(crate) struct DecisionTelemetry {
    requests: DecisionCounter,
    observations: DecisionCounter,
    tracer: Arc<BoxedTracer>,
}

impl DecisionTelemetry {
    pub(crate) fn new() -> Self {
        let tracer =
            opentelemetry::global::tracer_with_scope(default_instrumentation_scope!().clone());
        Self {
            requests: DecisionCounter::new(Mode::Enforce),
            observations: DecisionCounter::new(Mode::Observe),
            tracer: Arc::new(tracer),
        }
    }

    /// Start recording one request's decisions, under the current context's span.
    pub(crate) fn start(&self) -> Recording {
        Recording {
            telemetry: self.clone(),
            parent: Context::current(),
            start: SystemTime::now(),
            spans: Vec::new(),
        }
    }

    fn counter(&self, mode: Mode) -> &DecisionCounter {
        match mode {
            Mode::Enforce => &self.requests,
            Mode::Observe => &self.observations,
        }
    }
}

/// The decisions of one request.
///
/// Each decision is counted as it is recorded. Its span covers the whole evaluation, from
/// [`DecisionTelemetry::start`] to [`finish`](Self::finish).
pub(crate) struct Recording {
    telemetry: DecisionTelemetry,
    parent: Context,
    start: SystemTime,
    /// The attributes of each span to emit.
    spans: Vec<Vec<KeyValue>>,
}

impl Recording {
    /// Record that the list of limits in `mode` could not be resolved or checked, because of
    /// `error`.
    pub(crate) fn failed(&mut self, mode: Mode, error: &(dyn Error + 'static)) {
        let attributes = decision::failed(mode, error);
        self.telemetry.counter(mode).add(&attributes);
        self.spans.push(
            [mode_attribute(mode)]
                .into_iter()
                .chain(attributes)
                .collect(),
        );
    }

    /// Record the outcome of one checked limit.
    pub(crate) fn outcome(&mut self, outcome: &Outcome) {
        let attributes = match outcome.mode {
            Mode::Enforce => {
                let (decided_by, verdict) = outcome.verdict();
                decision::enforced(&outcome.classes, decided_by, verdict)
            }
            Mode::Observe => decision::observed(&outcome.classes, outcome.observation()),
        };
        self.telemetry.counter(outcome.mode).add(&attributes);

        let rejection_kind = match outcome.kind {
            RejectionKind::CallerAllowance => "caller_allowance",
            RejectionKind::ServiceCapacity => "service_capacity",
        };
        let mut span = vec![
            mode_attribute(outcome.mode),
            KeyValue::new(NAME_ATTR, outcome.name.as_str().to_string()),
            KeyValue::new(REJECTION_KIND_ATTR, rejection_kind),
        ];
        span.extend(attributes);
        if let Some((rate, decision)) = outcome.budget() {
            let quota = decision.quota();
            span.extend([
                KeyValue::new(LIMIT_ATTR, i64::from(rate.max())),
                KeyValue::new(PERIOD_ATTR, rate.per().as_secs_f64()),
                KeyValue::new(
                    REMAINING_ATTR,
                    i64::try_from(quota.remaining).unwrap_or(i64::MAX),
                ),
                KeyValue::new(RESET_AFTER_ATTR, quota.reset_after.as_secs_f64()),
            ]);
        }
        self.spans.push(span);
    }

    /// Emit the spans of every decision recorded, ending now.
    ///
    /// A span whose decision has an `error.type` has status Error.
    pub(crate) fn finish(self) {
        let end = SystemTime::now();
        let tracer = &*self.telemetry.tracer;
        for attributes in self.spans {
            let error_type = attributes
                .iter()
                .find(|attribute| attribute.key.as_str() == ERROR_TYPE_ATTR)
                .map(|attribute| attribute.value.to_string());
            let mut span = tracer
                .span_builder(SPAN_NAME)
                .with_kind(SpanKind::Internal)
                .with_start_time(self.start)
                .with_attributes(attributes)
                .start_with_context(tracer, &self.parent);
            if let Some(error_type) = error_type {
                span.set_status(Status::error(error_type));
            }
            span.end_with_timestamp(end);
        }
    }
}

fn mode_attribute(mode: Mode) -> KeyValue {
    let mode = match mode {
        Mode::Enforce => "enforce",
        Mode::Observe => "observe",
    };
    KeyValue::new(MODE_ATTR, mode)
}
