//! The error a rate-limit layer returns instead of calling its inner service.

use crate::rate_limit::QuotaSnapshot;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::config::RateError;
use crate::rate_limit::store::IdentityError;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::StoreError;
use apollo_errors::Error;
use apollo_errors::miette;
use std::time::Duration;

/// Why a rate-limit layer refused a request.
///
/// Render it with [`apollo_errors::tower_http::ErrorLayer`] or another `apollo-errors`
/// renderer. The response carries the variant's status, code and message, plus `Retry-After`
/// in whole seconds when the request exceeded an allowance. The rejected limits are available
/// through [`RateLimitError::rejections`] and are never rendered.
#[derive(Debug, Error, miette::Diagnostic)]
#[non_exhaustive]
pub enum RateLimitError {
    /// Every rejecting limit is a caller's exhausted allowance.
    #[error("The request exceeds its configured allowance. Reduce the request rate and retry.")]
    #[diagnostic(code(rate_limit::exceeded))]
    #[http_status(429)]
    CallerAllowanceExceeded {
        /// The rejected limits.
        rejections: RejectionSet,
        /// Seconds until every rejecting limit could admit one request.
        #[http_header("Retry-After")]
        retry_after: u64,
    },

    /// At least one rejecting limit protects service capacity, and every rejecting limit
    /// exhausted a budget.
    #[error("The service has insufficient capacity to handle the request. Please retry later.")]
    #[diagnostic(code(rate_limit::capacity_exceeded))]
    #[http_status(503)]
    ServiceCapacityExceeded {
        /// The rejected limits.
        rejections: RejectionSet,
        /// Seconds until every rejecting limit could admit one request.
        #[http_header("Retry-After")]
        retry_after: u64,
    },

    /// At least one limit rejected because the store could not answer and its unavailable
    /// policy is `deny`.
    #[error("Rate-limit checks are temporarily unavailable. Please retry later.")]
    #[diagnostic(code(rate_limit::unavailable))]
    #[http_status(503)]
    StoreUnavailable {
        /// The rejected limits.
        rejections: RejectionSet,
    },

    /// The limits returned for the request are invalid. No budget was checked.
    #[error("The service could not apply its rate-limit policy.")]
    #[diagnostic(code(rate_limit::invalid_policy))]
    #[http_status(500)]
    InvalidPolicy {
        /// What is invalid.
        #[source]
        cause: PolicyError,
    },

    /// The request's limits need more local state than its bounds allow. No budget was checked.
    #[error("Rate-limit state capacity is temporarily unavailable.")]
    #[diagnostic(code(rate_limit::state_capacity_exceeded))]
    #[http_status(503)]
    StateCapacityExceeded,
}

impl RateLimitError {
    /// Classify the enforced rejections of one request, or `None` if there are none.
    ///
    /// The variant depends only on which reasons and kinds are present, not on their order: any
    /// store denial, then any service-capacity exhaustion, then caller-allowance exhaustion.
    pub(crate) fn rejected(rejections: Vec<Rejection>) -> Option<Self> {
        if rejections.is_empty() {
            return None;
        }
        let mut retry_after = Some(Duration::ZERO);
        let mut capacity = false;
        for rejection in &rejections {
            match &rejection.reason {
                RejectionReason::QuotaExhausted {
                    retry_after: delay, ..
                } => {
                    retry_after = retry_after.map(|longest| longest.max(*delay));
                    capacity |= rejection.kind == RejectionKind::ServiceCapacity;
                }
                RejectionReason::StoreUnavailable(_) => retry_after = None,
            }
        }
        let rejections = RejectionSet(rejections);
        Some(match retry_after {
            None => Self::StoreUnavailable { rejections },
            Some(delay) => {
                let retry_after = whole_seconds(delay);
                if capacity {
                    Self::ServiceCapacityExceeded {
                        rejections,
                        retry_after,
                    }
                } else {
                    Self::CallerAllowanceExceeded {
                        rejections,
                        retry_after,
                    }
                }
            }
        })
    }

    /// The limits that rejected the request, or `None` when no budget was checked.
    pub fn rejections(&self) -> Option<&RejectionSet> {
        match self {
            Self::CallerAllowanceExceeded { rejections, .. }
            | Self::ServiceCapacityExceeded { rejections, .. }
            | Self::StoreUnavailable { rejections } => Some(rejections),
            Self::InvalidPolicy { .. } | Self::StateCapacityExceeded => None,
        }
    }
}

/// `delay` rounded up to whole seconds, so a client never retries too early.
fn whole_seconds(delay: Duration) -> u64 {
    let seconds = delay.as_secs();
    if delay.subsec_nanos() > 0 {
        seconds + 1
    } else {
        seconds
    }
}

/// Why the limits returned for a request are invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PolicyError {
    /// The request has more limits than one layer checks, counting both modes.
    #[error("a request may have at most {max} rate limits", max = super::MAX_LIMITS)]
    TooManyLimits,
    /// Two limits have the same name, in the same mode or across modes.
    #[error("a request may use each rate-limit name once")]
    DuplicateName,
    /// A limit or fallback rate is outside its bounds.
    #[error(transparent)]
    Rate(#[from] RateError),
    /// A limit's identity is invalid, such as an oversized key prefix.
    #[error(transparent)]
    Identity(IdentityError),
    /// A local limit or fallback has `max_keys` of zero or more than 10000000.
    #[error("`max_keys` must be from 1 through 10000000")]
    MaxKeys,
}

impl From<IdentityError> for PolicyError {
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::Rate(error) => Self::Rate(error),
            error => Self::Identity(error),
        }
    }
}

/// How a limit reports an exhausted budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RejectionKind {
    /// The caller exceeded an allowance they can address by sending fewer requests.
    CallerAllowance,
    /// The service cannot accommodate the request, whatever the caller does.
    ServiceCapacity,
}

impl RejectionKind {
    /// The diagnostic code of the error for an exhausted budget of this kind.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::CallerAllowance => "rate_limit::exceeded",
            Self::ServiceCapacity => "rate_limit::capacity_exceeded",
        }
    }
}

/// The diagnostic code of [`RateLimitError::StoreUnavailable`].
pub(crate) const STORE_UNAVAILABLE_CODE: &str = "rate_limit::unavailable";

/// Every enforced limit that rejected one request, in the order the limits were returned.
///
/// Never empty.
#[derive(Debug)]
pub struct RejectionSet(Vec<Rejection>);

impl RejectionSet {
    /// The rejections, in the order the limits were returned.
    pub fn iter(&self) -> impl Iterator<Item = &Rejection> {
        self.0.iter()
    }
}

/// One enforced limit that rejected a request.
#[derive(Debug)]
pub struct Rejection {
    pub(crate) name: ScopedLimitName,
    pub(crate) kind: RejectionKind,
    pub(crate) decided_by: DecidedBy,
    pub(crate) reason: RejectionReason,
}

impl Rejection {
    /// The limit's name.
    pub fn name(&self) -> &ScopedLimitName {
        &self.name
    }

    /// How the limit reports an exhausted budget.
    pub fn kind(&self) -> RejectionKind {
        self.kind
    }

    /// Which budget decided.
    pub fn decided_by(&self) -> DecidedBy {
        self.decided_by
    }

    /// Why the limit rejected.
    pub fn reason(&self) -> &RejectionReason {
        &self.reason
    }
}

/// Which budget decided a limit's outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecidedBy {
    /// A local limit's budget on this instance.
    Local,
    /// A global limit's shared budget in the store.
    Global,
    /// A global limit's unavailable policy, because the store could not answer.
    Fallback,
}

/// Why a limit rejected a request.
#[derive(Debug)]
#[non_exhaustive]
pub enum RejectionReason {
    /// The deciding budget is exhausted. For a local fallback, `rate` and `quota` are the
    /// fallback's.
    QuotaExhausted {
        /// The rate of the budget that decided.
        rate: RateConfig,
        /// The deciding budget, unchanged by the rejection.
        quota: QuotaSnapshot,
        /// How long until the deciding budget could admit one request.
        retry_after: Duration,
    },
    /// The store could not answer and the limit's unavailable policy is `deny`.
    StoreUnavailable(StoreError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate_limit::store::ProtocolError;

    fn exhausted(name: &str, kind: RejectionKind, retry_after: Duration) -> Rejection {
        Rejection {
            name: ScopedLimitName::new(name).unwrap(),
            kind,
            decided_by: DecidedBy::Local,
            reason: RejectionReason::QuotaExhausted {
                rate: RateConfig::new(1, Duration::from_secs(1)).unwrap(),
                quota: QuotaSnapshot {
                    remaining: 0,
                    reset_after: retry_after,
                },
                retry_after,
            },
        }
    }

    fn denied(name: &str) -> Rejection {
        Rejection {
            name: ScopedLimitName::new(name).unwrap(),
            kind: RejectionKind::CallerAllowance,
            decided_by: DecidedBy::Fallback,
            reason: RejectionReason::StoreUnavailable(ProtocolError::ReplyShape.into()),
        }
    }

    fn variant(rejections: Vec<Rejection>) -> &'static str {
        match RateLimitError::rejected(rejections) {
            Some(RateLimitError::CallerAllowanceExceeded { .. }) => "caller",
            Some(RateLimitError::ServiceCapacityExceeded { .. }) => "capacity",
            Some(RateLimitError::StoreUnavailable { .. }) => "unavailable",
            other => panic!("unexpected classification: {other:?}"),
        }
    }

    fn code(error: Option<RateLimitError>) -> String {
        miette::Diagnostic::code(&error.expect("a rejection"))
            .expect("a diagnostic code")
            .to_string()
    }

    #[test]
    fn telemetry_codes_are_the_codes_of_the_rejections() {
        let second = Duration::from_secs(1);
        for kind in [
            RejectionKind::CallerAllowance,
            RejectionKind::ServiceCapacity,
        ] {
            let error = RateLimitError::rejected(vec![exhausted("a", kind, second)]);
            assert_eq!(code(error), kind.code());
        }
        let error = RateLimitError::rejected(vec![denied("a")]);
        assert_eq!(code(error), STORE_UNAVAILABLE_CODE);
    }

    #[test]
    fn no_rejections_is_no_error() {
        assert!(RateLimitError::rejected(Vec::new()).is_none());
    }

    #[test]
    fn classification_does_not_depend_on_order() {
        let second = Duration::from_secs(1);
        let caller = || exhausted("a", RejectionKind::CallerAllowance, second);
        let capacity = || exhausted("b", RejectionKind::ServiceCapacity, second);

        assert_eq!(variant(vec![caller()]), "caller");
        assert_eq!(variant(vec![caller(), capacity()]), "capacity");
        assert_eq!(variant(vec![capacity(), caller()]), "capacity");
        assert_eq!(
            variant(vec![caller(), denied("c"), capacity()]),
            "unavailable"
        );
        assert_eq!(variant(vec![denied("c"), caller()]), "unavailable");
    }

    #[test]
    fn retry_after_is_the_longest_delay_rounded_up() {
        let error = RateLimitError::rejected(vec![
            exhausted(
                "a",
                RejectionKind::CallerAllowance,
                Duration::from_micros(333_334),
            ),
            exhausted(
                "b",
                RejectionKind::CallerAllowance,
                Duration::from_millis(5_001),
            ),
        ]);
        let Some(RateLimitError::CallerAllowanceExceeded { retry_after, .. }) = error else {
            panic!("expected an exhausted allowance");
        };
        assert_eq!(retry_after, 6);

        assert_eq!(whole_seconds(Duration::from_micros(1)), 1);
        assert_eq!(whole_seconds(Duration::from_secs(6)), 6);
    }
}
