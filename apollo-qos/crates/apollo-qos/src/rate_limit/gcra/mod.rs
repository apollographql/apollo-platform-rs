//! Exact Generic Cell Rate Algorithm (GCRA) decisions.
//!
//! A budget with `max` M and `per` P admits a burst of M requests and refills completely over P.
//! Its state is the theoretical arrival time (TAT): the instant at which all spent allowance
//! would be refilled. See [Rate Limiting, Cells, and GCRA](https://brandur.org/rate-limiting).
//!
//! [`decide`] is a pure function: the caller supplies the stored state and the current time, and
//! stores the returned state if it wants to keep the decision. Each admission adds exactly P/M
//! microseconds of debt; the TAT is kept as a whole number of microseconds plus a remainder in
//! units of 1/M microsecond, so repeated admissions never accumulate rounding error.

use crate::rate_limit::config::MAX_ALLOWANCE_US;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::config::RateError;
use std::time::Duration;

#[cfg(test)]
pub(crate) mod vectors;

/// The stored state of one budget: its theoretical arrival time.
///
/// The TAT is `whole_us + remainder / max` microseconds, for the `max` of the rate the state was
/// produced with. A state is only meaningful with that same rate.
// Used by tests until the local limiter stores GCRA state.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct GcraState {
    /// Whole microseconds of the TAT.
    pub(crate) whole_us: u64,
    /// Fraction of a microsecond, in units of `1 / max`. Always less than `max`.
    pub(crate) remainder: u64,
}

/// The outcome of checking one budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The request is within the budget and has spent one unit of it.
    Admitted {
        /// The budget after this admission.
        quota: QuotaSnapshot,
    },
    /// The budget is exhausted. Nothing was spent.
    Rejected {
        /// The budget, unchanged by this check.
        quota: QuotaSnapshot,
        /// How long until one request could be admitted.
        retry_after: Duration,
    },
}

impl Decision {
    /// Whether the request was admitted.
    pub fn is_admitted(&self) -> bool {
        matches!(self, Self::Admitted { .. })
    }

    /// The budget after this check.
    pub fn quota(&self) -> QuotaSnapshot {
        match self {
            Self::Admitted { quota } | Self::Rejected { quota, .. } => *quota,
        }
    }
}

/// A budget's allowance at the moment it was checked, assuming no further admissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaSnapshot {
    /// Whole requests the budget can still admit immediately.
    pub remaining: u64,
    /// How long until the full allowance returns.
    pub reset_after: Duration,
}

/// A GCRA input that cannot produce a decision.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum GcraError {
    /// The rate is outside the bounds the arithmetic relies on.
    #[error(transparent)]
    Rate(#[from] RateError),
    /// The clock is outside the range where the arithmetic stays exact.
    #[error("the clock is outside the supported range")]
    Clock,
    /// The stored state cannot have been produced with this rate at this time, for example after
    /// the clock moved backwards.
    #[error("the stored state is inconsistent with the rate and clock")]
    State,
}

/// Check one budget at time `now_us` microseconds.
///
/// Returns the decision and the state to store. An admission returns the advanced state; a
/// rejection returns the supplied state unchanged. Missing state means a full allowance.
///
/// `now_us` must come from a clock that never moves backwards for this budget.
///
/// # Errors
/// Returns [`GcraError::Rate`] for a rate outside its bounds, [`GcraError::Clock`] when `now_us`
/// exceeds 2^52-1 minus `per`, and [`GcraError::State`] when the state holds more debt than the
/// rate allows. The state is not changed on error.
// Used by tests until the local limiter calls it.
#[allow(dead_code)]
pub(crate) fn decide(
    state: Option<GcraState>,
    rate: &RateConfig,
    now_us: u64,
) -> Result<(Decision, GcraState), GcraError> {
    rate.check()?;
    let max = u64::from(rate.max());
    let per = rate.per_us();
    let allowance = max * per;
    if now_us > MAX_ALLOWANCE_US - per {
        return Err(GcraError::Clock);
    }

    let debt = match state {
        None => 0,
        Some(state) => debt_at(state, max, per, now_us)?,
    };
    if debt > allowance {
        return Err(GcraError::State);
    }

    let admitted_debt = debt + per;
    if admitted_debt <= allowance {
        let next = GcraState {
            whole_us: now_us + admitted_debt / max,
            remainder: admitted_debt % max,
        };
        let decision = Decision::Admitted {
            quota: quota(admitted_debt, max, per),
        };
        return Ok((decision, next));
    }

    // Rejection requires debt, and debt requires a stored state.
    let state = state.ok_or(GcraError::State)?;
    let decision = Decision::Rejected {
        quota: quota(debt, max, per),
        retry_after: Duration::from_micros((admitted_debt - allowance).div_ceil(max)),
    };
    Ok((decision, state))
}

/// Outstanding debt at `now_us`, in units of `1 / max` microsecond.
fn debt_at(state: GcraState, max: u64, per: u64, now_us: u64) -> Result<u64, GcraError> {
    if state.remainder >= max {
        return Err(GcraError::State);
    }
    if state.whole_us < now_us {
        return Ok(0);
    }
    let ahead = state.whole_us - now_us;
    // Bound before multiplying: a TAT more than `per` ahead holds more than a full allowance.
    if ahead > per {
        return Err(GcraError::State);
    }
    Ok(ahead * max + state.remainder)
}

fn quota(debt: u64, max: u64, per: u64) -> QuotaSnapshot {
    QuotaSnapshot {
        remaining: (max * per - debt) / per,
        reset_after: Duration::from_micros(debt.div_ceil(max)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate_limit::gcra::vectors::VECTORS;

    #[test]
    fn shared_vectors() {
        for vector in VECTORS {
            let rate = vector.rate();
            let mut state = None;
            for (index, step) in vector.steps.iter().enumerate() {
                let (decision, next) = decide(state, &rate, step.now_us)
                    .unwrap_or_else(|error| panic!("{} step {index}: {error}", vector.name));
                assert_eq!(
                    step.expected(),
                    decision,
                    "{} step {index} at {}µs",
                    vector.name,
                    step.now_us
                );
                state = Some(next);
            }
        }
    }

    #[test]
    fn rejection_leaves_state_unchanged() {
        let rate = RateConfig::new(1, Duration::from_secs(1)).unwrap();
        let (_, spent) = decide(None, &rate, 0).unwrap();
        let (decision, after) = decide(Some(spent), &rate, 10).unwrap();
        assert!(!decision.is_admitted());
        assert_eq!(spent, after);
    }

    #[test]
    fn expired_state_is_a_full_allowance() {
        let rate = RateConfig::new(2, Duration::from_secs(1)).unwrap();
        let (_, state) = decide(None, &rate, 0).unwrap();
        // TAT is 500000µs; long after it the budget is full again.
        let (decision, _) = decide(Some(state), &rate, 5_000_000).unwrap();
        assert_eq!(decision.quota().remaining, 1);
    }

    #[test]
    fn state_ahead_of_the_clock_by_more_than_per_is_an_error() {
        let rate = RateConfig::new(3, Duration::from_secs(1)).unwrap();
        let state = GcraState {
            whole_us: 1_000_001,
            remainder: 0,
        };
        assert_eq!(decide(Some(state), &rate, 0), Err(GcraError::State));
    }

    #[test]
    fn remainder_out_of_range_is_an_error() {
        let rate = RateConfig::new(3, Duration::from_secs(1)).unwrap();
        let state = GcraState {
            whole_us: 10,
            remainder: 3,
        };
        assert_eq!(decide(Some(state), &rate, 0), Err(GcraError::State));
    }

    #[test]
    fn rates_deserialized_without_validation_are_errors_not_panics() {
        let cases = [
            (serde_json::json!({ "max": 0, "per": "1s" }), RateError::Max),
            (
                serde_json::json!({ "max": 1, "per": "1ns" }),
                RateError::Per,
            ),
            (
                serde_json::json!({ "max": 1, "per": "1500ns" }),
                RateError::Per,
            ),
            (
                serde_json::json!({ "max": 1_000_000, "per": "24h" }),
                RateError::Allowance,
            ),
        ];
        for (json, expected) in cases {
            let rate: RateConfig = serde_json::from_value(json).expect("serde skips validation");
            assert_eq!(decide(None, &rate, 0), Err(GcraError::Rate(expected)));
        }
    }

    #[test]
    fn clock_beyond_exact_range_is_an_error() {
        let rate = RateConfig::new(1, Duration::from_secs(1)).unwrap();
        let limit = MAX_ALLOWANCE_US - 1_000_000;
        assert!(decide(None, &rate, limit).is_ok());
        assert_eq!(decide(None, &rate, limit + 1), Err(GcraError::Clock));
    }
}
