//! One budget generation: a limit's identity and rate in one mode, with its local budgets.

use crate::rate_limit::Decision;
use crate::rate_limit::config::GlobalLimitConfig;
use crate::rate_limit::config::LimitConfig;
use crate::rate_limit::config::LocalFallbackConfig;
use crate::rate_limit::config::LocalLimitConfig;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::OnUnavailableConfig;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::gcra;
use crate::rate_limit::gcra::GcraState;
use crate::rate_limit::layer::PolicyError;
use crate::rate_limit::layer::state::MAX_TOTAL_KEYS;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::key::check_key_prefix;
use crate::rate_limit::telemetry::state::EvictionCounter;
use crate::rate_limit::telemetry::state::MapOccupancy;
use moka::notification::RemovalCause;
use moka::ops::compute::Op;
use moka::sync::Cache;
use opentelemetry::StringValue;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// Identifies a generation within one mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GenerationId {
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
    /// A global limit, whose budgets live in the store. The store's namespace is not visible to
    /// the layer, so global limits differing only in namespace share one generation.
    Global {
        name: ScopedLimitName,
        key_prefix: Option<String>,
        rate: RateConfig,
    },
}

impl GenerationId {
    fn rate(&self) -> &RateConfig {
        match self {
            Self::Local { rate, .. } | Self::Fallback { rate, .. } | Self::Global { rate, .. } => {
                rate
            }
        }
    }
}

/// A generation to find or create, with the key capacity to reserve if it is new.
#[derive(Debug, Clone)]
pub(crate) struct GenerationRequest {
    pub(crate) id: GenerationId,
    /// The most client keys its local budgets retain; zero for a global limit.
    pub(crate) max_keys: u32,
    /// The policy class its local budgets are counted under if it is new; `None` for a global
    /// limit, which has none.
    pub(crate) policy_class: Option<StringValue>,
}

impl GenerationRequest {
    /// The generations the limit `name` uses: its own, then its local fallback's if it has one.
    /// Local budgets are counted under `policy_class`.
    pub(crate) fn for_limit(
        name: &ScopedLimitName,
        limit: &LimitConfig,
        policy_class: &StringValue,
    ) -> Result<Vec<Self>, PolicyError> {
        Ok(match limit {
            LimitConfig::Local(local) => vec![Self::local(name, local, policy_class)?],
            LimitConfig::Global(global) => {
                let mut requests = vec![Self::global(name, global)?];
                if let OnUnavailableConfig::Local(fallback) = &global.on_unavailable {
                    requests.push(Self::fallback(name, fallback, policy_class)?);
                }
                requests
            }
        })
    }

    /// The generation of the local limit `name`, whose budgets are counted under
    /// `policy_class`.
    pub(crate) fn local(
        name: &ScopedLimitName,
        local: &LocalLimitConfig,
        policy_class: &StringValue,
    ) -> Result<Self, PolicyError> {
        let id = GenerationId::Local {
            name: name.clone(),
            rate: local.rate.clone(),
        };
        Self::with_budgets(id, local.max_keys, policy_class)
    }

    /// The generation of the local fallback of the global limit `parent`, whose budgets are
    /// counted under `policy_class`.
    pub(crate) fn fallback(
        parent: &ScopedLimitName,
        fallback: &LocalFallbackConfig,
        policy_class: &StringValue,
    ) -> Result<Self, PolicyError> {
        let id = GenerationId::Fallback {
            parent: parent.clone(),
            rate: fallback.rate.clone(),
        };
        Self::with_budgets(id, fallback.max_keys, policy_class)
    }

    /// The generation of the global limit `name`, without its fallback.
    pub(crate) fn global(
        name: &ScopedLimitName,
        global: &GlobalLimitConfig,
    ) -> Result<Self, PolicyError> {
        global.rate.check()?;
        check_key_prefix(global.key_prefix.as_deref())?;
        let id = GenerationId::Global {
            name: name.clone(),
            key_prefix: global.key_prefix.clone(),
            rate: global.rate.clone(),
        };
        Ok(Self {
            id,
            max_keys: 0,
            policy_class: None,
        })
    }

    fn with_budgets(
        id: GenerationId,
        max_keys: u32,
        policy_class: &StringValue,
    ) -> Result<Self, PolicyError> {
        id.rate().check()?;
        if !(1..=MAX_TOTAL_KEYS).contains(&max_keys) {
            return Err(PolicyError::MaxKeys);
        }
        Ok(Self {
            id,
            max_keys,
            policy_class: Some(policy_class.clone()),
        })
    }
}

/// A generation shared by every layer and request that uses its identity.
pub(crate) struct Generation {
    rate: RateConfig,
    /// The client budgets of a local limit or fallback; `None` for a global limit.
    budgets: Option<Budgets>,
    /// State-clock microseconds by which everything this generation may have spent has refilled.
    refilled_at_us: AtomicU64,
}

impl Generation {
    /// Create the generation `request` asks for in `mode`, counting evictions from its local
    /// budgets on `evictions`.
    pub(super) fn new(
        request: &GenerationRequest,
        mode: Mode,
        evictions: &EvictionCounter,
    ) -> Self {
        let rate = request.id.rate().clone();
        let budgets = match request.id {
            GenerationId::Local { .. } | GenerationId::Fallback { .. } => {
                let evictions = Evictions {
                    counter: evictions.clone(),
                    mode,
                    policy_class: request
                        .policy_class
                        .clone()
                        .expect("a local limit or fallback has a policy class"),
                };
                Some(Budgets::new(&rate, request.max_keys, evictions))
            }
            GenerationId::Global { .. } => None,
        };
        Self {
            rate,
            budgets,
            refilled_at_us: AtomicU64::new(0),
        }
    }

    /// The rate every budget in this generation uses.
    pub(crate) fn rate(&self) -> &RateConfig {
        &self.rate
    }

    /// Check `key`'s local budget at `now_us`, spending one unit if it admits.
    ///
    /// # Panics
    /// Panics for the generation of a global limit, which has no local budgets.
    pub(crate) fn check(&self, key: &ClientKey, now_us: u64) -> Decision {
        let decision = self
            .budgets
            .as_ref()
            .expect("only local limits and fallbacks are checked locally")
            .check(&self.rate, key, now_us);
        if decision.is_admitted() {
            self.spent(now_us);
        }
        decision
    }

    /// Record that this generation may have spent a unit at `now_us`, for example through a
    /// store check that admitted or could not answer.
    pub(crate) fn spent(&self, now_us: u64) {
        let refilled_at = now_us.saturating_add(self.rate.per_us());
        self.refilled_at_us
            .fetch_max(refilled_at, Ordering::Relaxed);
    }

    /// Give the local budgets a new `max_keys`, which [`resize`](Self::resize) applies.
    pub(super) fn set_max_keys(&self, max_keys: u32) {
        if let Some(budgets) = &self.budgets {
            budgets.max_keys.store(max_keys, Ordering::Relaxed);
        }
    }

    /// Retain up to the latest `max_keys` client budgets, keeping every retained budget's spend.
    ///
    /// Returns once the budgets hold only the resized cache. Checks continue meanwhile.
    pub(crate) fn resize(&self) {
        if let Some(budgets) = &self.budgets {
            budgets.resize(&self.rate);
        }
    }

    /// Whether everything this generation may have spent has refilled by `now_us`.
    pub(super) fn refilled_by(&self, now_us: u64) -> bool {
        self.refilled_at_us.load(Ordering::Relaxed) <= now_us
    }

    /// How many client budgets its local budgets hold, or `None` for a global limit.
    pub(super) fn occupancy(&self) -> Option<MapOccupancy> {
        self.budgets.as_ref().map(Budgets::occupancy)
    }
}

/// Where a local budget map counts the live entries it evicts.
#[derive(Clone)]
struct Evictions {
    counter: EvictionCounter,
    mode: Mode,
    policy_class: StringValue,
}

/// The budgets of one local limit or fallback, one per client key.
///
/// Holds at most its `max_keys`. Beyond that, it may forget a key's spent allowance, which
/// weakens enforcement for that key. A key idle for longer than `per` has refilled completely,
/// so dropping it loses nothing.
struct Budgets {
    /// The bound the latest activation gave these budgets.
    max_keys: AtomicU32,
    caches: RwLock<Caches>,
    /// Held while resizing, so at most one cache is being replaced at a time.
    resizing: Mutex<()>,
    evictions: Evictions,
}

struct Caches {
    current: Cache<ClientKey, GcraState>,
    max_keys: u32,
    /// The cache a resize in progress is copying into `current`. A key missing from `current`
    /// continues from it, so checks during the copy keep their spend.
    replaced: Option<Cache<ClientKey, GcraState>>,
}

impl Budgets {
    fn new(rate: &RateConfig, max_keys: u32, evictions: Evictions) -> Self {
        let caches = Caches {
            current: cache(rate, max_keys, &evictions),
            max_keys,
            replaced: None,
        };
        Self {
            max_keys: AtomicU32::new(max_keys),
            caches: RwLock::new(caches),
            resizing: Mutex::new(()),
            evictions,
        }
    }

    /// The client budgets retained, across the current cache and any it is replacing.
    fn occupancy(&self) -> MapOccupancy {
        let caches = self.caches.read().expect("no code panics while resizing");
        let mut entries = 0;
        for cache in std::iter::once(&caches.current).chain(&caches.replaced) {
            cache.run_pending_tasks();
            entries += cache.entry_count();
        }
        MapOccupancy {
            mode: self.evictions.mode,
            policy_class: self.evictions.policy_class.clone(),
            entries,
        }
    }

    fn check(&self, rate: &RateConfig, key: &ClientKey, now_us: u64) -> Decision {
        let caches = self.caches.read().expect("no code panics while resizing");
        let mut decision = None;
        caches.current.entry(key.clone()).and_compute_with(|entry| {
            let state = match entry {
                Some(entry) => Some(entry.into_value()),
                None => caches
                    .replaced
                    .as_ref()
                    .and_then(|replaced| replaced.get(key)),
            };
            let (checked, next) = gcra::decide(state, rate, now_us)
                // Rates are validated before a generation is created, every stored state was
                // produced with its rate, and the clock stays exact for over a century of
                // uptime.
                .expect("local GCRA inputs are always valid");
            let admitted = checked.is_admitted();
            decision = Some(checked);
            if admitted { Op::Put(next) } else { Op::Nop }
        });
        decision.expect("the compute closure always runs")
    }

    /// Swap in a cache bounded by the latest `max_keys` and copy every retained budget into it.
    ///
    /// Checks hold the read lock while they compute, so none writes to the replaced cache after
    /// the swap, and a key missing from the resized cache continues from the replaced one.
    fn resize(&self, rate: &RateConfig) {
        let _resizing = self.resizing.lock().expect("no code panics while resizing");
        let max_keys = self.max_keys.load(Ordering::Relaxed);
        let (resized, replaced) = {
            let mut caches = self.caches.write().expect("no code panics while resizing");
            if caches.max_keys == max_keys {
                return;
            }
            let resized = cache(rate, max_keys, &self.evictions);
            let replaced = std::mem::replace(&mut caches.current, resized.clone());
            caches.max_keys = max_keys;
            caches.replaced = Some(replaced.clone());
            (resized, replaced)
        };

        // Each copy takes the same key lock as a check, so it either runs before a check and
        // hands it this state, or after one and keeps the check's newer state. A smaller bound
        // evicts budgets beyond it, as when a limit sees more clients than its `max_keys`.
        for (key, state) in &replaced {
            resized
                .entry(ClientKey::clone(&key))
                .and_compute_with(|existing| match existing {
                    Some(_) => Op::Nop,
                    None => Op::Put(state),
                });
        }
        resized.run_pending_tasks();
        self.caches
            .write()
            .expect("no code panics while resizing")
            .replaced = None;
    }
}

/// A cache of at most `max_keys` client budgets, which forgets a budget once it is idle for
/// long enough to refill and counts each budget it evicts earlier to stay within its bound.
fn cache(rate: &RateConfig, max_keys: u32, evictions: &Evictions) -> Cache<ClientKey, GcraState> {
    let evictions = evictions.clone();
    Cache::builder()
        .max_capacity(u64::from(max_keys))
        .time_to_idle(rate.per())
        .eviction_listener(move |_, _, cause| {
            if cause == RemovalCause::Size {
                evictions
                    .counter
                    .record(evictions.mode, &evictions.policy_class);
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A generation of one request per hour whose local budgets retain `max_keys` clients.
    fn generation(max_keys: u32) -> Generation {
        generation_with(1, max_keys)
    }

    /// A generation of `max` requests per hour whose local budgets retain `max_keys` clients.
    fn generation_with(max: u32, max_keys: u32) -> Generation {
        let config = LocalLimitConfig {
            rate: RateConfig::new(max, Duration::from_secs(3600)).unwrap(),
            max_keys,
        };
        let name = ScopedLimitName::new("limit").unwrap();
        let request = GenerationRequest::local(&name, &config, &"edge".into()).unwrap();
        Generation::new(&request, Mode::Enforce, &EvictionCounter::new())
    }

    fn client(index: usize) -> ClientKey {
        ClientKey::new(index.to_string()).unwrap()
    }

    fn resize(generation: &Generation, max_keys: u32) {
        generation.set_max_keys(max_keys);
        generation.resize();
    }

    /// Every budget the generation retains, across its current and any replaced cache.
    fn retained(generation: &Generation) -> u64 {
        let caches = generation.budgets.as_ref().unwrap().caches.read().unwrap();
        caches.current.run_pending_tasks();
        let replaced = caches.replaced.as_ref().map_or(0, |replaced| {
            replaced.run_pending_tasks();
            replaced.entry_count()
        });
        caches.current.entry_count() + replaced
    }

    #[test]
    fn resizing_keeps_spend_in_both_directions() {
        let generation = generation(10);
        for index in 0..10 {
            assert!(generation.check(&client(index), 0).is_admitted());
        }

        for max_keys in [20, 10] {
            resize(&generation, max_keys);
            for index in 0..10 {
                assert!(!generation.check(&client(index), 1).is_admitted());
            }
        }
    }

    #[test]
    fn repeated_resizes_retain_at_most_the_current_bound() {
        let generation = generation(10);
        for (round, max_keys) in [11, 10, 11, 10, 11].into_iter().enumerate() {
            // A minute apart, so every client's spend is still live at the last resize.
            let now_us = round as u64 * 60_000_000;
            for index in round * 10..round * 10 + 10 {
                assert!(generation.check(&client(index), now_us).is_admitted());
            }
            resize(&generation, max_keys);
            assert!(retained(&generation) <= u64::from(max_keys));
        }
    }

    #[test]
    fn a_shrink_below_the_retained_clients_evicts_down_to_the_new_bound() {
        let generation = generation(20);
        for index in 0..20 {
            assert!(generation.check(&client(index), 0).is_admitted());
        }
        resize(&generation, 5);
        assert!(retained(&generation) <= 5);
    }

    /// Resizes while other threads admit every client until its allowance runs out.
    ///
    /// The clock never advances, so each client admits exactly `ALLOWANCE` requests however the
    /// threads interleave: correct code cannot fail this test. A resize that loses a concurrent
    /// admission's spend lets that client admit again, so each lost write shows up as an extra
    /// admission. The window for one write is short, so the test copies every client through
    /// hundreds of resizes while admissions are running, which makes a lost write very likely
    /// whenever the copy can overwrite a check.
    #[test]
    fn concurrent_admissions_during_resizes_never_exceed_the_allowance() {
        const CLIENTS: usize = 256;
        const ALLOWANCE: usize = 400;
        const THREADS: usize = 4;

        let generation = generation_with(ALLOWANCE as u32, CLIENTS as u32);
        let admitted: Vec<AtomicU64> = (0..CLIENTS).map(|_| AtomicU64::new(0)).collect();
        let exhausted = AtomicU32::new(0);

        std::thread::scope(|scope| {
            for _ in 0..THREADS {
                scope.spawn(|| {
                    let mut any = true;
                    while any {
                        any = false;
                        for (index, count) in admitted.iter().enumerate() {
                            if generation.check(&client(index), 0).is_admitted() {
                                count.fetch_add(1, Ordering::Relaxed);
                                any = true;
                            }
                        }
                    }
                    exhausted.fetch_add(1, Ordering::Relaxed);
                });
            }
            // Capacities above the client count, so no resize evicts anyone.
            let mut max_keys = CLIENTS as u32;
            while exhausted.load(Ordering::Relaxed) < THREADS as u32 {
                max_keys = if max_keys == CLIENTS as u32 {
                    max_keys + 1
                } else {
                    CLIENTS as u32
                };
                resize(&generation, max_keys);
            }
        });

        let over: Vec<_> = admitted
            .iter()
            .map(|count| count.load(Ordering::Relaxed))
            .filter(|&count| count != ALLOWANCE as u64)
            .collect();
        assert!(
            over.is_empty(),
            "admissions per client off the allowance: {over:?}"
        );
    }
}
