//! Local and fallback budgets shared by every layer built from one [`RateLimitState`].

use crate::rate_limit::Decision;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::config::StateLimits;
use crate::rate_limit::gcra;
use crate::rate_limit::gcra::GcraState;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::ScopedLimitName;
use moka::ops::compute::Op;
use moka::sync::Cache;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use tokio::time::Instant;

/// The most local and fallback maps one mode may retain.
const MAX_GENERATIONS: u32 = 65_536;

/// The most keys one mode may reserve across its local and fallback maps.
pub(crate) const MAX_TOTAL_KEYS: u32 = 10_000_000;

/// The local and fallback budgets of an application, shared by every [`RateLimitLayer`] built
/// with a clone of it.
///
/// Create one state when the process starts and pass clones to every layer, including layers
/// rebuilt after a configuration reload. Layers sharing a state share their spent allowance:
/// a limit keeps its budget as long as its name and rate stay the same.
///
/// A budget's `max_keys` is fixed when the budget is first created. A later limit with the same
/// name and rate but a different `max_keys` continues the existing budget with its original
/// bound. To apply a new bound, change the limit's name or rate, which starts a fresh budget.
///
/// Each [`Mode`] has its own pool bounded by [`StateLimits`]. A request whose limits need a new
/// map beyond those bounds fails with [`RateLimitError::StateCapacityExceeded`]; existing maps
/// stay usable.
///
/// [`RateLimitLayer`]: crate::rate_limit::layer::RateLimitLayer
/// [`RateLimitError::StateCapacityExceeded`]: crate::rate_limit::layer::RateLimitError::StateCapacityExceeded
#[derive(Clone)]
pub struct RateLimitState {
    inner: Arc<Inner>,
}

struct Inner {
    /// Local budgets measure time from here, so tests can control it with tokio's clock.
    origin: Instant,
    enforce: Mutex<Pool>,
    observe: Mutex<Pool>,
}

/// Invalid [`StateLimits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StateLimitsError {
    /// `max_generations` is zero or larger than 65536.
    #[error("`max_generations` must be from 1 through {MAX_GENERATIONS}")]
    MaxGenerations,
    /// `max_total_keys` is zero or larger than 10000000.
    #[error("`max_total_keys` must be from 1 through {MAX_TOTAL_KEYS}")]
    MaxTotalKeys,
}

impl RateLimitState {
    /// Create an empty state bounded by `limits` in each mode.
    ///
    /// # Errors
    /// Returns [`StateLimitsError`] when a bound is outside its range, which is possible only for
    /// limits built without [`apollo_configuration::parse_yaml`].
    pub fn new(limits: StateLimits) -> Result<Self, StateLimitsError> {
        if !(1..=MAX_GENERATIONS).contains(&limits.max_generations) {
            return Err(StateLimitsError::MaxGenerations);
        }
        if !(1..=MAX_TOTAL_KEYS).contains(&limits.max_total_keys) {
            return Err(StateLimitsError::MaxTotalKeys);
        }
        Ok(Self {
            inner: Arc::new(Inner {
                origin: Instant::now(),
                enforce: Mutex::new(Pool::new(limits)),
                observe: Mutex::new(Pool::new(limits)),
            }),
        })
    }

    /// Microseconds since the state was created, on a clock that never moves backwards.
    pub(crate) fn now_us(&self) -> u64 {
        u64::try_from(self.inner.origin.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    /// Find or create the maps for `requests` in `mode`'s pool.
    ///
    /// Either every map is available and returned in request order, or nothing changes.
    pub(crate) fn reserve(
        &self,
        mode: Mode,
        requests: &[MapRequest],
    ) -> Result<Vec<LocalMap>, CapacityExceeded> {
        let pool = match mode {
            Mode::Enforce => &self.inner.enforce,
            Mode::Observe => &self.inner.observe,
        };
        pool.lock()
            .expect("no code panics while holding the pool lock")
            .reserve(requests)
    }
}

/// Which map a local check or fallback uses. Maps are shared by every layer and request that
/// asks for the same identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum MapId {
    /// An ordinary local limit.
    Local {
        name: ScopedLimitName,
        rate: RateConfig,
    },
    /// The local fallback of a global limit, shared across the parent's global rates.
    Fallback {
        parent: ScopedLimitName,
        rate: RateConfig,
    },
}

impl MapId {
    pub(crate) fn rate(&self) -> &RateConfig {
        match self {
            Self::Local { rate, .. } | Self::Fallback { rate, .. } => rate,
        }
    }
}

/// A map to find or create, with the key capacity to reserve if it is new.
#[derive(Debug, Clone)]
pub(crate) struct MapRequest {
    pub(crate) id: MapId,
    pub(crate) max_keys: u32,
}

/// Creating the requested maps would exceed the pool's [`StateLimits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CapacityExceeded;

struct Pool {
    limits: StateLimits,
    maps: HashMap<MapId, LocalMap>,
    reserved_keys: u64,
}

impl Pool {
    fn new(limits: StateLimits) -> Self {
        Self {
            limits,
            maps: HashMap::new(),
            reserved_keys: 0,
        }
    }

    fn reserve(&mut self, requests: &[MapRequest]) -> Result<Vec<LocalMap>, CapacityExceeded> {
        let mut new: Vec<&MapRequest> = Vec::new();
        let mut seen = HashSet::new();
        for request in requests {
            // An existing map keeps the `max_keys` it was created and reserved with.
            if !self.maps.contains_key(&request.id) && seen.insert(&request.id) {
                new.push(request);
            }
        }
        let generations = self.maps.len() + new.len();
        let keys = self.reserved_keys
            + new
                .iter()
                .map(|request| u64::from(request.max_keys))
                .sum::<u64>();
        if generations > self.limits.max_generations as usize
            || keys > u64::from(self.limits.max_total_keys)
        {
            return Err(CapacityExceeded);
        }

        for request in new {
            self.maps.insert(request.id.clone(), LocalMap::new(request));
        }
        self.reserved_keys = keys;
        Ok(requests
            .iter()
            .map(|request| self.maps[&request.id].clone())
            .collect())
    }
}

/// The budgets of one local limit or fallback, one per client key.
///
/// Holds at most its `max_keys`. Beyond that, the map may forget a key's spent allowance, which
/// weakens enforcement for that key. A key idle for longer than `per` has refilled completely,
/// so dropping it loses nothing.
#[derive(Clone)]
pub(crate) struct LocalMap {
    rate: RateConfig,
    budgets: Cache<ClientKey, GcraState>,
}

impl LocalMap {
    fn new(request: &MapRequest) -> Self {
        let rate = request.id.rate().clone();
        let budgets = Cache::builder()
            .max_capacity(u64::from(request.max_keys))
            .time_to_idle(rate.per())
            .build();
        Self { rate, budgets }
    }

    /// The rate every budget in this map uses.
    pub(crate) fn rate(&self) -> &RateConfig {
        &self.rate
    }

    /// Check `key`'s budget at `now_us`, spending one unit if it admits.
    pub(crate) fn check(&self, key: &ClientKey, now_us: u64) -> Decision {
        let mut decision = None;
        self.budgets.entry(key.clone()).and_compute_with(|entry| {
            let (checked, next) =
                gcra::decide(entry.map(|entry| entry.into_value()), &self.rate, now_us)
                    // Rates are validated before a map is created, every stored state was produced
                    // with this map's rate, and the clock stays exact for over a century of uptime.
                    .expect("local GCRA inputs are always valid");
            let admitted = checked.is_admitted();
            decision = Some(checked);
            if admitted { Op::Put(next) } else { Op::Nop }
        });
        decision.expect("the compute closure always runs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn limits(max_generations: u32, max_total_keys: u32) -> StateLimits {
        StateLimits {
            max_generations,
            max_total_keys,
        }
    }

    fn local(name: &str, max: u32, max_keys: u32) -> MapRequest {
        MapRequest {
            id: MapId::Local {
                name: ScopedLimitName::new(name).unwrap(),
                rate: RateConfig::new(max, Duration::from_secs(60)).unwrap(),
            },
            max_keys,
        }
    }

    #[test]
    fn rejects_out_of_range_limits() {
        assert_eq!(
            RateLimitState::new(limits(0, 1)).err(),
            Some(StateLimitsError::MaxGenerations)
        );
        assert_eq!(
            RateLimitState::new(limits(1, MAX_TOTAL_KEYS + 1)).err(),
            Some(StateLimitsError::MaxTotalKeys)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn reserving_the_same_identity_shares_its_budgets() {
        let state = RateLimitState::new(limits(4, 100)).unwrap();
        let client = ClientKey::new("c").unwrap();
        let first = &state.reserve(Mode::Enforce, &[local("a", 2, 10)]).unwrap()[0];
        assert!(first.check(&client, state.now_us()).is_admitted());

        let again = &state.reserve(Mode::Enforce, &[local("a", 2, 10)]).unwrap()[0];
        assert!(again.check(&client, state.now_us()).is_admitted());
        assert!(!first.check(&client, state.now_us()).is_admitted());
    }

    #[tokio::test(start_paused = true)]
    async fn modes_have_separate_pools_and_budgets() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let client = ClientKey::new("c").unwrap();
        let enforced = state.reserve(Mode::Enforce, &[local("a", 1, 10)]).unwrap();
        let observed = state.reserve(Mode::Observe, &[local("a", 1, 10)]).unwrap();
        assert!(enforced[0].check(&client, state.now_us()).is_admitted());
        assert!(observed[0].check(&client, state.now_us()).is_admitted());
    }

    #[test]
    fn a_batch_beyond_the_bounds_changes_nothing() {
        let state = RateLimitState::new(limits(3, 15)).unwrap();
        state.reserve(Mode::Enforce, &[local("a", 1, 10)]).unwrap();

        // Too many keys, then too many maps: neither batch reserves anything.
        let too_many_keys = [local("b", 1, 3), local("c", 1, 3)];
        let too_many_maps = [local("b", 1, 1), local("c", 1, 1), local("d", 1, 1)];
        assert_eq!(
            state.reserve(Mode::Enforce, &too_many_keys).err(),
            Some(CapacityExceeded)
        );
        assert_eq!(
            state.reserve(Mode::Enforce, &too_many_maps).err(),
            Some(CapacityExceeded)
        );

        // Both bounds still have exactly the room left before the failed batches, and an
        // existing map needs no more room.
        assert!(
            state
                .reserve(Mode::Enforce, &[local("b", 1, 4), local("c", 1, 1)])
                .is_ok()
        );
        assert!(state.reserve(Mode::Enforce, &[local("a", 1, 10)]).is_ok());
        assert_eq!(
            state.reserve(Mode::Enforce, &[local("d", 1, 1)]).err(),
            Some(CapacityExceeded)
        );
    }

    #[test]
    fn repeated_identities_in_one_batch_reserve_once() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let maps = state
            .reserve(Mode::Enforce, &[local("a", 1, 10), local("a", 1, 10)])
            .unwrap();
        assert_eq!(maps.len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn budgets_refill_with_the_clock() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let client = ClientKey::new("c").unwrap();
        let map = &state.reserve(Mode::Enforce, &[local("a", 1, 10)]).unwrap()[0];
        assert!(map.check(&client, state.now_us()).is_admitted());
        assert!(!map.check(&client, state.now_us()).is_admitted());

        tokio::time::advance(Duration::from_secs(60)).await;
        assert!(map.check(&client, state.now_us()).is_admitted());
    }
}
