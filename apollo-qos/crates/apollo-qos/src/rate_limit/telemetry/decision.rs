//! The counters of rate-limit decisions: `apollo.qos.rate_limit.requests` for enforced checks,
//! shared by both rate-limit layers, and `apollo.qos.rate_limit.observations` for observed ones.

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use std::error::Error;

use super::ERROR_CODE_ATTR;
use super::ERROR_TYPE_ATTR;
use super::OTHER;
use super::POLICY_CLASS_ATTR;
use super::RATE_CLASS_ATTR;
use super::REASON_ATTR;
use super::SCOPE_ATTR;
use crate::metrics::STATUS_ACCEPTED;
use crate::metrics::STATUS_REJECTED;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::classes::ClassLabels;
use crate::rate_limit::layer::error::STORE_UNAVAILABLE_CODE;

const STATUS_ATTR: &str = "apollo.qos.rate_limit.status";
const DECIDED_BY_ATTR: &str = "apollo.qos.rate_limit.decided_by";
const OUTCOME_ATTR: &str = "apollo.qos.rate_limit.observation.outcome";
const FALLBACK_OUTCOME_ATTR: &str = "apollo.qos.rate_limit.observation.fallback_outcome";

/// The reason and `error.type` of a limits callback or list that failed before any check.
const CALLBACK_ERROR: &str = "callback_error";
/// The reason and `error.type` of a check the store could not answer.
const STORE_UNAVAILABLE: &str = "store_unavailable";

const WOULD_ALLOW: &str = "would_allow";
const WOULD_REJECT: &str = "would_reject";
const CANNOT_EVALUATE: &str = "cannot_evaluate";

/// How one enforced rate-limit check decided.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Verdict {
    /// The checked budget admitted.
    Admitted,
    /// The store could not answer and the limit's unavailable policy admitted.
    AllowedUnavailable,
    /// The checked budget was exhausted. `code` is the diagnostic code of the rejection.
    Exhausted {
        kind: RejectionKind,
        code: &'static str,
    },
    /// The store could not answer and the limit's unavailable policy rejected. `code` is the
    /// diagnostic code of the rejection.
    DeniedUnavailable { code: &'static str },
}

impl Verdict {
    /// The attributes of an enforced check that `decided_by` decided with this verdict.
    fn attributes(self, decided_by: DecidedBy) -> Vec<KeyValue> {
        let (scope, decided_by) = match decided_by {
            DecidedBy::Local => ("local", "local"),
            DecidedBy::Global => ("global", "global"),
            DecidedBy::Fallback => ("global", "fallback"),
        };
        let (status, reason, error) = match self {
            Self::Admitted => (STATUS_ACCEPTED, "admitted", None),
            Self::AllowedUnavailable => (STATUS_ACCEPTED, STORE_UNAVAILABLE, None),
            Self::Exhausted { kind, code } => {
                let error_type = match kind {
                    RejectionKind::CallerAllowance => "quota_exhausted",
                    RejectionKind::ServiceCapacity => "capacity_exhausted",
                };
                (STATUS_REJECTED, "quota_exhausted", Some((error_type, code)))
            }
            Self::DeniedUnavailable { code } => (
                STATUS_REJECTED,
                STORE_UNAVAILABLE,
                Some((STORE_UNAVAILABLE, code)),
            ),
        };
        let mut attributes = vec![
            KeyValue::new(SCOPE_ATTR, scope),
            KeyValue::new(STATUS_ATTR, status),
            KeyValue::new(DECIDED_BY_ATTR, decided_by),
            KeyValue::new(REASON_ATTR, reason),
        ];
        if let Some((error_type, code)) = error {
            attributes.push(KeyValue::new(ERROR_TYPE_ATTR, error_type));
            attributes.push(KeyValue::new(ERROR_CODE_ATTR, code));
        }
        attributes
    }
}

/// How one observed rate-limit check would have decided.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Observation {
    /// A local budget was checked, and would or would not admit.
    Local { would_allow: bool },
    /// The store answered for a global budget, which would or would not admit.
    Global { would_allow: bool },
    /// The store could not answer, so the global budget's decision is unknown. The limit's
    /// unavailable policy would or would not admit.
    CannotEvaluate { fallback_would_allow: bool },
}

impl Observation {
    fn attributes(self) -> Vec<KeyValue> {
        let measured = |scope, would_allow| {
            let (outcome, reason) = if would_allow {
                (WOULD_ALLOW, "admitted")
            } else {
                (WOULD_REJECT, "quota_exhausted")
            };
            vec![
                KeyValue::new(SCOPE_ATTR, scope),
                KeyValue::new(OUTCOME_ATTR, outcome),
                KeyValue::new(REASON_ATTR, reason),
            ]
        };
        match self {
            Self::Local { would_allow } => measured("local", would_allow),
            Self::Global { would_allow } => measured("global", would_allow),
            Self::CannotEvaluate {
                fallback_would_allow,
            } => {
                let fallback = if fallback_would_allow {
                    WOULD_ALLOW
                } else {
                    WOULD_REJECT
                };
                vec![
                    KeyValue::new(SCOPE_ATTR, "global"),
                    KeyValue::new(OUTCOME_ATTR, CANNOT_EVALUATE),
                    KeyValue::new(FALLBACK_OUTCOME_ATTR, fallback),
                    KeyValue::new(REASON_ATTR, STORE_UNAVAILABLE),
                    KeyValue::new(ERROR_TYPE_ATTR, STORE_UNAVAILABLE),
                    KeyValue::new(ERROR_CODE_ATTR, STORE_UNAVAILABLE_CODE),
                ]
            }
        }
    }
}

/// Counts enforced rate-limit checks on `apollo.qos.rate_limit.requests`.
///
/// Each check records its classes, which budget decided, whether it admitted and why. A
/// rejection also records its `error.type` and diagnostic code.
#[derive(Clone, Debug)]
pub(crate) struct RequestCounter {
    counter: Counter<u64>,
}

impl RequestCounter {
    pub(crate) fn new() -> Self {
        let counter = counter(
            "apollo.qos.rate_limit.requests",
            "Number of enforced rate-limit checks and failures to resolve enforced limits",
        );
        Self { counter }
    }

    /// Record one completed check of an enforced limit.
    pub(crate) fn record(&self, classes: &ClassLabels, decided_by: DecidedBy, verdict: Verdict) {
        let attributes = with_classes(classes, verdict.attributes(decided_by));
        self.counter.add(1, &attributes);
    }

    /// Record that the enforced limits of a request could not be resolved or checked, because
    /// of `error`.
    pub(crate) fn record_failure(&self, error: &(dyn Error + 'static)) {
        let mut attributes = vec![KeyValue::new(STATUS_ATTR, STATUS_REJECTED)];
        attributes.extend(failure_attributes(error));
        self.counter.add(1, &attributes);
    }
}

/// Counts observed rate-limit checks on `apollo.qos.rate_limit.observations`.
///
/// Each check records its classes and what it would have decided. A check the store could not
/// answer records `cannot_evaluate`, whatever its unavailable policy would decide.
#[derive(Clone, Debug)]
pub(crate) struct ObservationCounter {
    counter: Counter<u64>,
}

impl ObservationCounter {
    pub(crate) fn new() -> Self {
        let counter = counter(
            "apollo.qos.rate_limit.observations",
            "Number of observed rate-limit checks and failures to resolve observed limits",
        );
        Self { counter }
    }

    /// Record one completed check of an observed limit.
    pub(crate) fn record(&self, classes: &ClassLabels, observation: Observation) {
        let attributes = with_classes(classes, observation.attributes());
        self.counter.add(1, &attributes);
    }

    /// Record that the observed limits of a request could not be resolved or checked, because
    /// of `error`.
    pub(crate) fn record_failure(&self, error: &(dyn Error + 'static)) {
        let mut attributes = vec![KeyValue::new(OUTCOME_ATTR, CANNOT_EVALUATE)];
        attributes.extend(failure_attributes(error));
        self.counter.add(1, &attributes);
    }
}

fn counter(name: &'static str, description: &'static str) -> Counter<u64> {
    opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
        .u64_counter(name)
        .with_description(description)
        .with_unit("{request}")
        .build()
}

fn with_classes(classes: &ClassLabels, attributes: Vec<KeyValue>) -> Vec<KeyValue> {
    [
        KeyValue::new(POLICY_CLASS_ATTR, classes.policy_class.clone()),
        KeyValue::new(RATE_CLASS_ATTR, classes.rate_class.clone()),
    ]
    .into_iter()
    .chain(attributes)
    .collect()
}

/// The attributes of a list that failed with `error` before any check, in either mode.
fn failure_attributes(error: &(dyn Error + 'static)) -> [KeyValue; 3] {
    [
        KeyValue::new(REASON_ATTR, CALLBACK_ERROR),
        KeyValue::new(ERROR_TYPE_ATTR, CALLBACK_ERROR),
        KeyValue::new(
            ERROR_CODE_ATTR,
            apollo_errors::diagnostic_code(error).unwrap_or(OTHER),
        ),
    ]
}
