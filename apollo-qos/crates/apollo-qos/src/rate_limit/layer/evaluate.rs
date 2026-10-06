//! Checking every prepared limit of a request and recording each outcome.

use crate::rate_limit::Decision;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::Rejection;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::RejectionReason;
use crate::rate_limit::layer::classes::ClassLabels;
use crate::rate_limit::layer::error::STORE_UNAVAILABLE_CODE;
use crate::rate_limit::layer::prepare::Check;
use crate::rate_limit::layer::prepare::Entry;
use crate::rate_limit::layer::prepare::OnUnavailable;
use crate::rate_limit::layer::state::RateLimitState;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::ProtocolError;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::StoreError;
use crate::rate_limit::telemetry::decision::Observation;
use crate::rate_limit::telemetry::decision::Verdict;
use std::sync::Arc;
use tower::BoxError;
use tower::Service;
use tower::ServiceExt as _;

/// The outcome of one limit for one request.
pub(crate) struct Outcome {
    pub(crate) mode: Mode,
    pub(crate) name: ScopedLimitName,
    pub(crate) kind: RejectionKind,
    pub(crate) classes: ClassLabels,
    pub(crate) result: CheckResult,
}

pub(crate) enum CheckResult {
    /// A local limit's budget decided.
    Local {
        rate: RateConfig,
        decision: Decision,
    },
    /// A global limit's shared budget decided.
    Global {
        rate: RateConfig,
        decision: Decision,
    },
    /// The store could not answer a global limit, so its unavailable policy decided.
    Unavailable {
        cause: StoreError,
        fallback: Fallback,
    },
}

pub(crate) enum Fallback {
    Allowed,
    Denied,
    Local {
        rate: RateConfig,
        decision: Decision,
    },
}

impl Outcome {
    /// Which budget decided this outcome, and how.
    pub(crate) fn verdict(&self) -> (DecidedBy, Verdict) {
        let budget = |decision: &Decision| match decision {
            Decision::Admitted { .. } => Verdict::Admitted,
            Decision::Rejected { .. } => Verdict::Exhausted {
                kind: self.kind,
                code: self.kind.code(),
            },
        };
        match &self.result {
            CheckResult::Local { decision, .. } => (DecidedBy::Local, budget(decision)),
            CheckResult::Global { decision, .. } => (DecidedBy::Global, budget(decision)),
            CheckResult::Unavailable { fallback, .. } => {
                let verdict = match fallback {
                    Fallback::Allowed => Verdict::AllowedUnavailable,
                    Fallback::Denied => Verdict::DeniedUnavailable {
                        code: STORE_UNAVAILABLE_CODE,
                    },
                    Fallback::Local { decision, .. } => budget(decision),
                };
                (DecidedBy::Fallback, verdict)
            }
        }
    }

    /// The rate and decision of the budget that decided, unless an unavailable policy decided
    /// without one.
    pub(crate) fn budget(&self) -> Option<(&RateConfig, &Decision)> {
        match &self.result {
            CheckResult::Local { rate, decision }
            | CheckResult::Global { rate, decision }
            | CheckResult::Unavailable {
                fallback: Fallback::Local { rate, decision },
                ..
            } => Some((rate, decision)),
            CheckResult::Unavailable { .. } => None,
        }
    }

    /// What this outcome of an observed limit would have decided.
    pub(crate) fn observation(&self) -> Observation {
        match &self.result {
            CheckResult::Local { decision, .. } => Observation::Local {
                would_allow: decision.is_admitted(),
            },
            CheckResult::Global { decision, .. } => Observation::Global {
                would_allow: decision.is_admitted(),
            },
            CheckResult::Unavailable { fallback, .. } => Observation::CannotEvaluate {
                fallback_would_allow: match fallback {
                    Fallback::Allowed => true,
                    Fallback::Denied => false,
                    Fallback::Local { decision, .. } => decision.is_admitted(),
                },
            },
        }
    }

    /// The rejection this outcome represents, if it rejects.
    pub(crate) fn into_rejection(self) -> Option<Rejection> {
        let (decided_by, reason) = match self.result {
            CheckResult::Local { rate, decision } => (DecidedBy::Local, exhausted(rate, decision)?),
            CheckResult::Global { rate, decision } => {
                (DecidedBy::Global, exhausted(rate, decision)?)
            }
            CheckResult::Unavailable { cause, fallback } => {
                let reason = match fallback {
                    Fallback::Allowed => return None,
                    Fallback::Denied => RejectionReason::StoreUnavailable(cause),
                    Fallback::Local { rate, decision } => exhausted(rate, decision)?,
                };
                (DecidedBy::Fallback, reason)
            }
        };
        Some(Rejection {
            name: self.name,
            kind: self.kind,
            decided_by,
            reason,
        })
    }
}

fn exhausted(rate: RateConfig, decision: Decision) -> Option<RejectionReason> {
    match decision {
        Decision::Admitted { .. } => None,
        Decision::Rejected { quota, retry_after } => Some(RejectionReason::QuotaExhausted {
            rate,
            quota,
            retry_after,
        }),
    }
}

/// Check every entry, sending all global checks to `store` in one call.
///
/// Every entry is checked whatever its siblings decide, and an admitting check spends its budget
/// even if another rejects. A global limit the store could not answer applies its unavailable
/// policy. Outcomes are in entry order.
pub(crate) async fn evaluate<S>(
    entries: Vec<Entry>,
    state: &RateLimitState,
    store: S,
) -> Vec<Outcome>
where
    S: Service<Vec<LimitCheck>, Response = Vec<Result<Decision, StoreError>>, Error = BoxError>,
{
    let checks = entries
        .iter()
        .filter_map(|entry| match &entry.check {
            Check::Global { check, .. } => Some(check.clone()),
            Check::Local(_) => None,
        })
        .collect();
    let mut answers = ask(store, checks).await.into_iter();

    entries
        .into_iter()
        .map(|entry| {
            let result = match entry.check {
                Check::Local(generation) => CheckResult::Local {
                    rate: generation.rate().clone(),
                    decision: generation.check(&entry.key, state.now_us()),
                },
                Check::Global {
                    check,
                    generation,
                    on_unavailable,
                } => {
                    let answer = answers.next().expect("one answer per global check");
                    // Anything but a quota rejection may have spent, including a failed store
                    // request whose check was applied before its reply was lost.
                    if !matches!(answer, Ok(Decision::Rejected { .. })) {
                        generation.spent(state.now_us());
                    }
                    match answer {
                        Ok(decision) => CheckResult::Global {
                            rate: check.rate().clone(),
                            decision,
                        },
                        Err(cause) => CheckResult::Unavailable {
                            cause,
                            fallback: match on_unavailable {
                                OnUnavailable::Allow => Fallback::Allowed,
                                OnUnavailable::Deny => Fallback::Denied,
                                OnUnavailable::Local(fallback) => Fallback::Local {
                                    rate: fallback.rate().clone(),
                                    decision: fallback.check(&entry.key, state.now_us()),
                                },
                            },
                        },
                    }
                }
            };
            Outcome {
                mode: entry.mode,
                name: entry.name,
                kind: entry.kind,
                classes: entry.classes,
                result,
            }
        })
        .collect()
}

/// One answer per check. The store is not called when there are no checks.
///
/// A store that cannot attempt the batch, including one whose circuit is open, fails every
/// check with its error as the cause.
async fn ask<S>(store: S, checks: Vec<LimitCheck>) -> Vec<Result<Decision, StoreError>>
where
    S: Service<Vec<LimitCheck>, Response = Vec<Result<Decision, StoreError>>, Error = BoxError>,
{
    let count = checks.len();
    if count == 0 {
        return Vec::new();
    }
    let failure = match store.oneshot(checks).await {
        Ok(answers) if answers.len() == count => return answers,
        Ok(_) => ProtocolError::ReplyShape.into(),
        Err(error) => StoreError::Request(Arc::from(error)),
    };
    vec![Err(failure); count]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate_limit::config::LimitConfig;
    use crate::rate_limit::config::StateLimits;
    use crate::rate_limit::layer::AllowedClasses;
    use crate::rate_limit::layer::MetricClasses;
    use crate::rate_limit::layer::ResolvedLimit;
    use crate::rate_limit::layer::prepare::prepare;
    use crate::rate_limit::store::ClientKey;
    use crate::rate_limit::store::NoStore;
    use std::collections::HashSet;
    use std::time::Duration;

    /// Check one limit, configured by `yaml`, in `mode` for one request, with no store.
    async fn check(state: &RateLimitState, mode: Mode, yaml: &str) -> Outcome {
        let limit: LimitConfig = apollo_configuration::parse_yaml(yaml, &Default::default())
            .expect("valid limit configuration");
        let resolved = ResolvedLimit::new(
            ScopedLimitName::new("limit").unwrap(),
            ClientKey::new("c").unwrap(),
            limit,
            MetricClasses::new("edge", "default"),
            RejectionKind::CallerAllowance,
        );
        let classes = AllowedClasses::new(["edge"], ["default"]).unwrap();
        let entries = prepare(
            vec![resolved],
            mode,
            1,
            &mut HashSet::new(),
            state,
            &classes,
        )
        .expect("a valid list");
        let mut outcomes = evaluate(entries, state, NoStore).await;
        let outcome = outcomes.pop().expect("one outcome per entry");
        assert_eq!(outcome.mode, mode);
        outcome
    }

    /// Check one observed limit, configured by `yaml`, for one request.
    async fn observe(state: &RateLimitState, yaml: &str) -> Outcome {
        check(state, Mode::Observe, yaml).await
    }

    /// Whether the local fallback of an unanswered global limit admitted.
    fn fallback_admitted(outcome: &Outcome) -> bool {
        match &outcome.result {
            CheckResult::Unavailable {
                fallback: Fallback::Local { decision, .. },
                ..
            } => decision.is_admitted(),
            _ => panic!("expected an unanswered limit with a local fallback"),
        }
    }

    /// A global limit whose fallback admits one request a minute.
    const ONE_FALLBACK: &str = "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 10 } } }";

    /// Whether a local outcome would admit.
    fn would_allow(outcome: Outcome) -> bool {
        match outcome.result {
            CheckResult::Local { decision, .. } => decision.is_admitted(),
            _ => panic!("expected a local decision"),
        }
    }

    fn state() -> RateLimitState {
        RateLimitState::new(StateLimits {
            max_generations: 4,
            max_total_keys: 100,
        })
        .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn an_observed_limit_reports_would_allow_and_would_reject_and_spends_only_on_allow() {
        let state = state();
        let per_second = "local: { max: 1, per: 1s, max_keys: 10 }";

        assert!(would_allow(observe(&state, per_second).await));
        assert!(!would_allow(observe(&state, per_second).await));
        assert!(!would_allow(observe(&state, per_second).await));

        // Had the would-reject checks spent, the budget would still be exhausted a second later.
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(would_allow(observe(&state, per_second).await));
    }

    #[tokio::test(start_paused = true)]
    async fn an_unanswered_observed_limit_is_unavailable_whatever_its_fallback_decides() {
        let state = state();
        let deny = observe(&state, "global: { max: 1, per: 1s, on_unavailable: deny }").await;
        let allow = observe(&state, "global: { max: 1, per: 1s, on_unavailable: allow }").await;

        assert!(matches!(
            deny.result,
            CheckResult::Unavailable {
                fallback: Fallback::Denied,
                ..
            }
        ));
        assert!(matches!(
            allow.result,
            CheckResult::Unavailable {
                fallback: Fallback::Allowed,
                ..
            }
        ));

        // Even an admitting fallback leaves the global budget unanswered, never a would-allow.
        let fallback = observe(&state, ONE_FALLBACK).await;
        assert!(fallback_admitted(&fallback));
    }

    #[tokio::test(start_paused = true)]
    async fn an_admitted_unanswered_limit_keeps_the_store_error_that_caused_it() {
        let state = state();
        let outcome = check(
            &state,
            Mode::Enforce,
            "global: { max: 1, per: 1s, on_unavailable: allow }",
        )
        .await;

        let CheckResult::Unavailable {
            cause: StoreError::Request(cause),
            fallback: Fallback::Allowed,
        } = &outcome.result
        else {
            panic!("expected an admitted, unanswered limit");
        };
        assert!(cause.is::<crate::rate_limit::store::NoStoreError>());
        assert!(outcome.into_rejection().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn enforced_and_observed_fallbacks_do_not_share_spend() {
        let state = state();
        let enforce = || check(&state, Mode::Enforce, ONE_FALLBACK);
        let observe = || observe(&state, ONE_FALLBACK);

        // Each mode's one-request fallback admits once, whatever the other mode spent.
        assert!(fallback_admitted(&observe().await));
        assert!(fallback_admitted(&enforce().await));
        assert!(!fallback_admitted(&enforce().await));
        assert!(!fallback_admitted(&observe().await));
    }
}
