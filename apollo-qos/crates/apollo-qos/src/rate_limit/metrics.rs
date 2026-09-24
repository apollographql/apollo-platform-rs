//! The `apollo.qos.rate_limit.requests` counter, shared by both rate-limit layers.

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;

use crate::metrics::STATUS_ACCEPTED;
use crate::metrics::STATUS_REJECTED;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::classes::ClassLabels;

const POLICY_CLASS_ATTR: &str = "apollo.qos.rate_limit.policy_class";
const RATE_CLASS_ATTR: &str = "apollo.qos.rate_limit.rate_class";
const SCOPE_ATTR: &str = "apollo.qos.rate_limit.scope";
const STATUS_ATTR: &str = "apollo.qos.rate_limit.status";
const DECIDED_BY_ATTR: &str = "apollo.qos.rate_limit.decided_by";
const REASON_ATTR: &str = "apollo.qos.rate_limit.reason";
const ERROR_CODE_ATTR: &str = "apollo.qos.rate_limit.error.code";
const ERROR_TYPE_ATTR: &str = "error.type";

/// The reason and `error.type` of a limits callback or list that failed before any check.
const CALLBACK_ERROR: &str = "callback_error";

/// The diagnostic code recorded for an error that has no registered Apollo code.
const OTHER_CODE: &str = "_OTHER";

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
        let counter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .u64_counter("apollo.qos.rate_limit.requests")
                .with_description(
                    "Number of enforced rate-limit checks and failures to resolve enforced limits",
                )
                .with_unit("{request}")
                .build();
        Self { counter }
    }

    /// Record one completed check of an enforced limit.
    pub(crate) fn record(&self, classes: &ClassLabels, decided_by: DecidedBy, verdict: Verdict) {
        let (scope, decided_by) = match decided_by {
            DecidedBy::Local => ("local", "local"),
            DecidedBy::Global => ("global", "global"),
            DecidedBy::Fallback => ("global", "fallback"),
        };
        let (status, reason, error) = match verdict {
            Verdict::Admitted => (STATUS_ACCEPTED, "admitted", None),
            Verdict::AllowedUnavailable => (STATUS_ACCEPTED, "store_unavailable", None),
            Verdict::Exhausted { kind, code } => {
                let error_type = match kind {
                    RejectionKind::CallerAllowance => "quota_exhausted",
                    RejectionKind::ServiceCapacity => "capacity_exhausted",
                };
                (STATUS_REJECTED, "quota_exhausted", Some((error_type, code)))
            }
            Verdict::DeniedUnavailable { code } => (
                STATUS_REJECTED,
                "store_unavailable",
                Some(("store_unavailable", code)),
            ),
        };
        let mut attributes = vec![
            KeyValue::new(POLICY_CLASS_ATTR, classes.policy_class.clone()),
            KeyValue::new(RATE_CLASS_ATTR, classes.rate_class.clone()),
            KeyValue::new(SCOPE_ATTR, scope),
            KeyValue::new(STATUS_ATTR, status),
            KeyValue::new(DECIDED_BY_ATTR, decided_by),
            KeyValue::new(REASON_ATTR, reason),
        ];
        if let Some((error_type, code)) = error {
            attributes.push(KeyValue::new(ERROR_TYPE_ATTR, error_type));
            attributes.push(KeyValue::new(ERROR_CODE_ATTR, code));
        }
        self.counter.add(1, &attributes);
    }

    /// Record that the enforced limits of a request could not be resolved or checked, because
    /// of `error`.
    pub(crate) fn record_failure(&self, error: &(dyn std::error::Error + 'static)) {
        self.counter.add(
            1,
            &[
                KeyValue::new(STATUS_ATTR, STATUS_REJECTED),
                KeyValue::new(REASON_ATTR, CALLBACK_ERROR),
                KeyValue::new(ERROR_TYPE_ATTR, CALLBACK_ERROR),
                KeyValue::new(ERROR_CODE_ATTR, error_code(error)),
            ],
        );
    }
}

/// The registered diagnostic code of `error`, or `_OTHER`.
fn error_code(error: &(dyn std::error::Error + 'static)) -> &'static str {
    apollo_errors::diagnostic_code(error).unwrap_or(OTHER_CODE)
}
