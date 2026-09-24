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
use crate::rate_limit::config::Mode;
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

/// The counter attributes of an enforced check with `classes` that `decided_by` decided.
pub(super) fn enforced(
    classes: &ClassLabels,
    decided_by: DecidedBy,
    verdict: Verdict,
) -> Vec<KeyValue> {
    with_classes(classes, verdict.attributes(decided_by))
}

/// The counter attributes of an observed check with `classes`.
pub(super) fn observed(classes: &ClassLabels, observation: Observation) -> Vec<KeyValue> {
    with_classes(classes, observation.attributes())
}

/// The counter attributes of a list in `mode` that failed with `error` before any check.
pub(super) fn failed(mode: Mode, error: &(dyn Error + 'static)) -> Vec<KeyValue> {
    let outcome = match mode {
        Mode::Enforce => KeyValue::new(STATUS_ATTR, STATUS_REJECTED),
        Mode::Observe => KeyValue::new(OUTCOME_ATTR, CANNOT_EVALUATE),
    };
    vec![
        outcome,
        KeyValue::new(REASON_ATTR, CALLBACK_ERROR),
        KeyValue::new(ERROR_TYPE_ATTR, CALLBACK_ERROR),
        KeyValue::new(
            ERROR_CODE_ATTR,
            apollo_errors::diagnostic_code(error).unwrap_or(OTHER),
        ),
    ]
}

/// The decision counter of one mode: `apollo.qos.rate_limit.requests` for enforced checks and
/// `apollo.qos.rate_limit.observations` for observed ones.
#[derive(Clone, Debug)]
pub(crate) struct DecisionCounter {
    counter: Counter<u64>,
}

impl DecisionCounter {
    pub(crate) fn new(mode: Mode) -> Self {
        let (name, description) = match mode {
            Mode::Enforce => (
                "apollo.qos.rate_limit.requests",
                "Number of enforced rate-limit checks and failures to resolve enforced limits",
            ),
            Mode::Observe => (
                "apollo.qos.rate_limit.observations",
                "Number of observed rate-limit checks and failures to resolve observed limits",
            ),
        };
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter(name)
                .with_description(description)
                .with_unit("{request}")
                .build();
        Self { counter }
    }

    /// Record one enforced check with `classes` that `decided_by` decided.
    pub(crate) fn record(&self, classes: &ClassLabels, decided_by: DecidedBy, verdict: Verdict) {
        self.add(&enforced(classes, decided_by, verdict));
    }

    pub(super) fn add(&self, attributes: &[KeyValue]) {
        self.counter.add(1, attributes);
    }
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
