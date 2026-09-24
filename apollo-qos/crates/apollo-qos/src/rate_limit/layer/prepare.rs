//! Validating a resolved list and finding its generations, before any budget is checked.

use crate::rate_limit::config::LimitConfig;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::OnUnavailableConfig;
use crate::rate_limit::layer::AllowedClasses;
use crate::rate_limit::layer::PolicyError;
use crate::rate_limit::layer::RateLimitError;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::ResolvedLimit;
use crate::rate_limit::layer::classes::ClassLabels;
use crate::rate_limit::layer::state::CapacityExceeded;
use crate::rate_limit::layer::state::Generation;
use crate::rate_limit::layer::state::GenerationRequest;
use crate::rate_limit::layer::state::RateLimitState;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::ScopedLimitName;
use std::collections::HashSet;
use std::sync::Arc;

/// A validated limit, ready to check.
pub(crate) struct Entry<G = Arc<Generation>> {
    pub(crate) mode: Mode,
    pub(crate) name: ScopedLimitName,
    pub(crate) kind: RejectionKind,
    pub(crate) classes: ClassLabels,
    pub(crate) key: ClientKey,
    pub(crate) check: Check<G>,
}

/// How to check a limit. `G` is a generation it uses, or `()` before they are admitted.
///
/// Holding the generations keeps them from being retired while the request checks them.
pub(crate) enum Check<G = Arc<Generation>> {
    Local(G),
    Global {
        check: LimitCheck,
        generation: G,
        on_unavailable: OnUnavailable<G>,
    },
}

/// What a global limit does when the store cannot answer.
pub(crate) enum OnUnavailable<G = Arc<Generation>> {
    Allow,
    Deny,
    Local(G),
}

impl Check<()> {
    /// Attach the next admitted generations, in the order this check requested them.
    fn attach(self, generations: &mut impl Iterator<Item = Arc<Generation>>) -> Check {
        let mut next = || {
            generations
                .next()
                .expect("one admitted generation per request")
        };
        match self {
            Self::Local(()) => Check::Local(next()),
            Self::Global {
                check,
                generation: (),
                on_unavailable,
            } => Check::Global {
                check,
                generation: next(),
                on_unavailable: match on_unavailable {
                    OnUnavailable::Allow => OnUnavailable::Allow,
                    OnUnavailable::Deny => OnUnavailable::Deny,
                    OnUnavailable::Local(()) => OnUnavailable::Local(next()),
                },
            },
        }
    }
}

/// Why a list cannot be checked.
#[derive(Debug)]
pub(crate) enum Refusal {
    Invalid(PolicyError),
    Capacity,
}

impl From<PolicyError> for Refusal {
    fn from(error: PolicyError) -> Self {
        Self::Invalid(error)
    }
}

impl From<CapacityExceeded> for Refusal {
    fn from(_: CapacityExceeded) -> Self {
        Self::Capacity
    }
}

impl From<Refusal> for RateLimitError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Invalid(cause) => Self::InvalidPolicy { cause },
            Refusal::Capacity => Self::StateCapacityExceeded,
        }
    }
}

/// Validate `limits` for `mode` and find or create their generations.
///
/// `room` is how many more limits the request may have, and `names` holds the names already
/// used by the request, to which this list's names are added. Each entry records with its
/// `classes` labels. Either the whole list is ready to check, or no state changes.
pub(crate) fn prepare(
    limits: Vec<ResolvedLimit>,
    mode: Mode,
    room: usize,
    names: &mut HashSet<ScopedLimitName>,
    state: &RateLimitState,
    classes: &AllowedClasses,
) -> Result<Vec<Entry>, Refusal> {
    if limits.len() > room {
        return Err(PolicyError::TooManyLimits.into());
    }

    let mut requests = Vec::new();
    let mut pending = Vec::with_capacity(limits.len());
    for limit in limits {
        if !names.insert(limit.name.clone()) {
            return Err(PolicyError::DuplicateName.into());
        }
        let labels = classes.labels(&limit.classes);
        let check = match limit.limit {
            LimitConfig::Local(local) => {
                requests.push(GenerationRequest::local(
                    &limit.name,
                    &local,
                    &labels.policy_class,
                )?);
                Check::Local(())
            }
            LimitConfig::Global(global) => {
                requests.push(GenerationRequest::global(&limit.name, &global)?);
                let check = LimitCheck::new(
                    mode,
                    limit.name.clone(),
                    global.key_prefix.as_deref(),
                    global.rate,
                    &limit.key,
                )
                .map_err(PolicyError::from)?;
                let on_unavailable = match global.on_unavailable {
                    OnUnavailableConfig::Allow => OnUnavailable::Allow,
                    OnUnavailableConfig::Deny => OnUnavailable::Deny,
                    OnUnavailableConfig::Local(fallback) => {
                        requests.push(GenerationRequest::fallback(
                            &limit.name,
                            &fallback,
                            &labels.policy_class,
                        )?);
                        OnUnavailable::Local(())
                    }
                };
                Check::Global {
                    check,
                    generation: (),
                    on_unavailable,
                }
            }
        };
        pending.push(Entry {
            mode,
            name: limit.name,
            kind: limit.rejection_kind,
            classes: labels,
            key: limit.key,
            check,
        });
    }

    let mut generations = state.admit(mode, &requests)?.into_iter();
    Ok(pending
        .into_iter()
        .map(|entry| Entry {
            mode: entry.mode,
            name: entry.name,
            kind: entry.kind,
            classes: entry.classes,
            key: entry.key,
            check: entry.check.attach(&mut generations),
        })
        .collect())
}
