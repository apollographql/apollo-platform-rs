//! Validating a resolved list and finding its local state, before any budget is checked.

use crate::rate_limit::config::LimitConfig;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::OnUnavailableConfig;
use crate::rate_limit::layer::PolicyError;
use crate::rate_limit::layer::RateLimitError;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::layer::ResolvedLimit;
use crate::rate_limit::layer::state::CapacityExceeded;
use crate::rate_limit::layer::state::LocalMap;
use crate::rate_limit::layer::state::MAX_TOTAL_KEYS;
use crate::rate_limit::layer::state::MapId;
use crate::rate_limit::layer::state::MapRequest;
use crate::rate_limit::layer::state::RateLimitState;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::ScopedLimitName;
use std::collections::HashSet;

/// A validated limit, ready to check.
pub(crate) struct Entry<M = LocalMap> {
    pub(crate) mode: Mode,
    pub(crate) name: ScopedLimitName,
    pub(crate) kind: RejectionKind,
    pub(crate) key: ClientKey,
    pub(crate) check: Check<M>,
}

/// How to check a limit. `M` is its local map, or `()` before the maps are reserved.
pub(crate) enum Check<M = LocalMap> {
    Local(M),
    Global {
        check: LimitCheck,
        on_unavailable: OnUnavailable<M>,
    },
}

/// What a global limit does when the store cannot answer.
pub(crate) enum OnUnavailable<M = LocalMap> {
    Allow,
    Deny,
    Local(M),
}

impl Check<()> {
    /// Attach the next reserved map, if this check uses one.
    fn attach(self, maps: &mut impl Iterator<Item = LocalMap>) -> Check {
        let mut next = || maps.next().expect("one reserved map per request");
        match self {
            Self::Local(()) => Check::Local(next()),
            Self::Global {
                check,
                on_unavailable,
            } => Check::Global {
                check,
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

/// Validate `limits` for `mode` and find or create their local maps.
///
/// `room` is how many more limits the request may have, and `names` holds the names already
/// used by the request, to which this list's names are added. Either the whole list is ready to
/// check, or no state changes.
pub(crate) fn prepare(
    limits: Vec<ResolvedLimit>,
    mode: Mode,
    room: usize,
    names: &mut HashSet<ScopedLimitName>,
    state: &RateLimitState,
) -> Result<Vec<Entry>, Refusal> {
    if limits.len() > room {
        return Err(PolicyError::TooManyLimits.into());
    }

    let mut maps = Vec::new();
    let mut pending = Vec::with_capacity(limits.len());
    for limit in limits {
        if !names.insert(limit.name.clone()) {
            return Err(PolicyError::DuplicateName.into());
        }
        let check = match limit.limit {
            LimitConfig::Local(local) => {
                let id = MapId::Local {
                    name: limit.name.clone(),
                    rate: local.rate,
                };
                maps.push(map_request(id, local.max_keys)?);
                Check::Local(())
            }
            LimitConfig::Global(global) => {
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
                        let id = MapId::Fallback {
                            parent: limit.name.clone(),
                            rate: fallback.rate,
                        };
                        maps.push(map_request(id, fallback.max_keys)?);
                        OnUnavailable::Local(())
                    }
                };
                Check::Global {
                    check,
                    on_unavailable,
                }
            }
        };
        pending.push(Entry {
            mode,
            name: limit.name,
            kind: limit.rejection_kind,
            key: limit.key,
            check,
        });
    }

    // Checks take their maps in the order they requested them.
    let mut maps = state.reserve(mode, &maps)?.into_iter();
    Ok(pending
        .into_iter()
        .map(|entry| Entry {
            mode: entry.mode,
            name: entry.name,
            kind: entry.kind,
            key: entry.key,
            check: entry.check.attach(&mut maps),
        })
        .collect())
}

fn map_request(id: MapId, max_keys: u32) -> Result<MapRequest, PolicyError> {
    id.rate().check()?;
    if !(1..=MAX_TOTAL_KEYS).contains(&max_keys) {
        return Err(PolicyError::MaxKeys);
    }
    Ok(MapRequest { id, max_keys })
}
