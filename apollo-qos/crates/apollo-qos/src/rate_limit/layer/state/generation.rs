//! One budget generation: a limit's identity and rate in one mode, with its local budgets.

use crate::rate_limit::Decision;
use crate::rate_limit::config::GlobalLimitConfig;
use crate::rate_limit::config::LocalFallbackConfig;
use crate::rate_limit::config::LocalLimitConfig;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::gcra;
use crate::rate_limit::gcra::GcraState;
use crate::rate_limit::layer::PolicyError;
use crate::rate_limit::layer::state::MAX_TOTAL_KEYS;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::key::check_key_prefix;
use moka::ops::compute::Op;
use moka::sync::Cache;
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
}

impl GenerationRequest {
    /// The generation of the local limit `name`.
    pub(crate) fn local(
        name: &ScopedLimitName,
        local: &LocalLimitConfig,
    ) -> Result<Self, PolicyError> {
        let id = GenerationId::Local {
            name: name.clone(),
            rate: local.rate.clone(),
        };
        Self::with_budgets(id, local.max_keys)
    }

    /// The generation of the local fallback of the global limit `parent`.
    pub(crate) fn fallback(
        parent: &ScopedLimitName,
        fallback: &LocalFallbackConfig,
    ) -> Result<Self, PolicyError> {
        let id = GenerationId::Fallback {
            parent: parent.clone(),
            rate: fallback.rate.clone(),
        };
        Self::with_budgets(id, fallback.max_keys)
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
        Ok(Self { id, max_keys: 0 })
    }

    fn with_budgets(id: GenerationId, max_keys: u32) -> Result<Self, PolicyError> {
        id.rate().check()?;
        if !(1..=MAX_TOTAL_KEYS).contains(&max_keys) {
            return Err(PolicyError::MaxKeys);
        }
        Ok(Self { id, max_keys })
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
    pub(super) fn new(request: &GenerationRequest) -> Self {
        let rate = request.id.rate().clone();
        let budgets = match request.id {
            GenerationId::Local { .. } | GenerationId::Fallback { .. } => {
                Some(Budgets::new(&rate, request.max_keys))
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

    /// Whether everything this generation may have spent has refilled by `now_us`.
    pub(super) fn refilled_by(&self, now_us: u64) -> bool {
        self.refilled_at_us.load(Ordering::Relaxed) <= now_us
    }
}

/// The budgets of one local limit or fallback, one per client key.
///
/// Holds at most its `max_keys`. Beyond that, it may forget a key's spent allowance, which
/// weakens enforcement for that key. A key idle for longer than `per` has refilled completely,
/// so dropping it loses nothing.
struct Budgets {
    cache: Cache<ClientKey, GcraState>,
}

impl Budgets {
    fn new(rate: &RateConfig, max_keys: u32) -> Self {
        let cache = Cache::builder()
            .max_capacity(u64::from(max_keys))
            .time_to_idle(rate.per())
            .build();
        Self { cache }
    }

    fn check(&self, rate: &RateConfig, key: &ClientKey, now_us: u64) -> Decision {
        let mut decision = None;
        self.cache.entry(key.clone()).and_compute_with(|entry| {
            let (checked, next) = gcra::decide(entry.map(|entry| entry.into_value()), rate, now_us)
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
}
