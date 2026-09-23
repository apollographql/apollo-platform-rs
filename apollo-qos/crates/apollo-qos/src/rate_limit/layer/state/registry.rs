//! The bounded registry of generations, one pool per mode.
//!
//! A request admits the generations it checks. A configuration first provisions its generations,
//! which holds their capacity without changing what requests see, then activates them, which
//! applies its `max_keys` and [`StateLimits`] and leases the generations until the configuration
//! is released.

use crate::rate_limit::config::Mode;
use crate::rate_limit::config::StateLimits;
use crate::rate_limit::layer::state::generation::Generation;
use crate::rate_limit::layer::state::generation::GenerationId;
use crate::rate_limit::layer::state::generation::GenerationRequest;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

/// Creating the requested generations would exceed the pool's [`StateLimits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CapacityExceeded;

/// Both modes, in the order a request resolves them.
const MODES: [Mode; 2] = [Mode::Enforce, Mode::Observe];

/// One value for each mode.
#[derive(Default)]
pub(super) struct PerMode<T> {
    enforce: T,
    observe: T,
}

impl<T> PerMode<T> {
    fn get(&self, mode: Mode) -> &T {
        match mode {
            Mode::Enforce => &self.enforce,
            Mode::Observe => &self.observe,
        }
    }

    pub(super) fn get_mut(&mut self, mode: Mode) -> &mut T {
        match mode {
            Mode::Enforce => &mut self.enforce,
            Mode::Observe => &mut self.observe,
        }
    }
}

/// The capacity a configuration holds in one pool between being provisioned and activated.
#[derive(Default)]
pub(super) struct Provision {
    generations: Vec<Provisioned>,
    new_generations: usize,
    extra_keys: u64,
}

struct Provisioned {
    request: GenerationRequest,
    /// Whether the generation already existed and the provision leased it, so it cannot be
    /// retired before activation.
    leased: bool,
}

/// A configuration that has been provisioned but not yet activated or abandoned.
pub(super) struct Pending {
    id: u64,
    provisions: PerMode<Provision>,
}

/// The generations an active configuration leases.
pub(super) type Leases = PerMode<Vec<GenerationId>>;

/// What activating a configuration changed.
pub(super) struct Activation {
    pub(super) leases: Leases,
    /// Generations whose `max_keys` changed, to [`resize`](Generation::resize) once the
    /// registry is unlocked.
    pub(super) resized: Vec<Arc<Generation>>,
}

pub(super) struct Registry {
    limits: StateLimits,
    /// The limits of every pending configuration. New reservations must fit all of them, so
    /// whichever activates, the pools stay within its limits.
    pending: HashMap<u64, StateLimits>,
    next_pending: u64,
    pools: PerMode<Pool>,
}

impl Registry {
    pub(super) fn new(limits: StateLimits) -> Self {
        Self {
            limits,
            pending: HashMap::new(),
            next_pending: 0,
            pools: PerMode::default(),
        }
    }

    /// Find or create the generations for `requests` in `mode`'s pool, retiring generations
    /// nothing needs any more when there is no room for new ones.
    ///
    /// Either every generation is available and returned in request order, or nothing changes.
    pub(super) fn admit(
        &mut self,
        mode: Mode,
        requests: &[GenerationRequest],
        now_us: u64,
    ) -> Result<Vec<Arc<Generation>>, CapacityExceeded> {
        let bound = self.bound(self.limits);
        self.pools.get_mut(mode).admit(bound, requests, now_us)
    }

    /// Hold the capacity for a configuration with `limits` that uses `requests`, without
    /// changing any generation that requests use.
    ///
    /// Fails with the first mode whose pool cannot hold the configuration. A failure holds
    /// nothing, although unused generations may have been retired while looking for room.
    pub(super) fn provision(
        &mut self,
        limits: StateLimits,
        requests: &PerMode<Vec<GenerationRequest>>,
        now_us: u64,
    ) -> Result<Pending, Mode> {
        let bound = self.bound(limits);
        let mut provisions = PerMode::<Provision>::default();
        for mode in MODES {
            *provisions.get_mut(mode) = self
                .pools
                .get_mut(mode)
                .provision(bound, requests.get(mode), now_us)
                .ok_or(mode)?;
        }
        for mode in MODES {
            self.pools.get_mut(mode).hold(provisions.get(mode));
        }

        let id = self.next_pending;
        self.next_pending += 1;
        self.pending.insert(id, limits);
        Ok(Pending { id, provisions })
    }

    /// Serve `pending`: apply its limits and reserve its `max_keys`, and lease its generations.
    pub(super) fn activate(&mut self, mut pending: Pending) -> Activation {
        self.limits = self
            .pending
            .remove(&pending.id)
            .expect("a pending configuration activates once");
        let mut activation = Activation {
            leases: Leases::default(),
            resized: Vec::new(),
        };
        for mode in MODES {
            let provision = std::mem::take(pending.provisions.get_mut(mode));
            *activation.leases.get_mut(mode) = self
                .pools
                .get_mut(mode)
                .activate(provision, &mut activation.resized);
        }
        activation
    }

    /// Release the capacity `pending` holds, leaving the serving configuration as it was.
    pub(super) fn abandon(&mut self, mut pending: Pending) {
        self.pending.remove(&pending.id);
        for mode in MODES {
            let provision = std::mem::take(pending.provisions.get_mut(mode));
            self.pools.get_mut(mode).abandon(provision);
        }
    }

    /// Release an active configuration's leases. Its generations are retired later, when
    /// nothing uses them and their spend has refilled.
    pub(super) fn release(&mut self, leases: &Leases) {
        for mode in MODES {
            self.pools.get_mut(mode).release(leases.get(mode));
        }
    }

    /// The tightest of `limits` and every pending configuration's limits.
    fn bound(&self, limits: StateLimits) -> StateLimits {
        self.pending
            .values()
            .fold(limits, |bound, pending| StateLimits {
                max_generations: bound.max_generations.min(pending.max_generations),
                max_total_keys: bound.max_total_keys.min(pending.max_total_keys),
            })
    }
}

#[derive(Default)]
struct Pool {
    records: HashMap<GenerationId, Record>,
    /// The sum of every record's `max_keys`.
    reserved_keys: u64,
    /// Generations and keys held by pending configurations.
    provisional_generations: usize,
    provisional_keys: u64,
}

struct Record {
    /// Cloned for each request that uses the generation, so any other reference is in flight.
    generation: Arc<Generation>,
    /// The key capacity reserved for the generation, which its local budgets retain.
    max_keys: u32,
    /// Pending and active configurations that use the generation.
    leases: usize,
}

impl Record {
    /// Whether forgetting this generation could lose spent allowance or affect a request or
    /// configuration.
    fn in_use(&mut self, now_us: u64) -> bool {
        // `get_mut` succeeds only without other references, and synchronizes with their release,
        // so the refill time read afterwards includes every spend they recorded.
        self.leases > 0
            || Arc::get_mut(&mut self.generation).is_none()
            || !self.generation.refilled_by(now_us)
    }
}

impl Pool {
    fn admit(
        &mut self,
        bound: StateLimits,
        requests: &[GenerationRequest],
        now_us: u64,
    ) -> Result<Vec<Arc<Generation>>, CapacityExceeded> {
        let fits = |pool: &Self| {
            let mut seen = HashSet::new();
            let new: Vec<_> = requests
                .iter()
                .filter(|request| {
                    !pool.records.contains_key(&request.id) && seen.insert(&request.id)
                })
                .collect();
            let keys = new.iter().map(|request| u64::from(request.max_keys)).sum();
            pool.fits(bound, new.len(), keys)
        };
        if !fits(self) {
            self.retire(now_us);
            if !fits(self) {
                return Err(CapacityExceeded);
            }
        }

        for request in requests {
            // A request's `max_keys` does not resize an existing generation; only activating a
            // configuration does.
            if !self.records.contains_key(&request.id) {
                self.insert(request, 0);
            }
        }
        Ok(requests
            .iter()
            .map(|request| self.records[&request.id].generation.clone())
            .collect())
    }

    /// What holding `requests` would take, retiring unused generations if it would not fit.
    fn provision(
        &mut self,
        bound: StateLimits,
        requests: &[GenerationRequest],
        now_us: u64,
    ) -> Option<Provision> {
        let provision = self.plan(requests);
        if self.fits(bound, provision.new_generations, provision.extra_keys) {
            return Some(provision);
        }
        self.retire(now_us);
        let provision = self.plan(requests);
        self.fits(bound, provision.new_generations, provision.extra_keys)
            .then_some(provision)
    }

    /// Each distinct generation in `requests`, with the capacity it needs beyond what is
    /// reserved already. A generation requested with several `max_keys` uses the largest.
    fn plan(&self, requests: &[GenerationRequest]) -> Provision {
        let mut distinct: HashMap<&GenerationId, &GenerationRequest> = HashMap::new();
        for request in requests {
            distinct
                .entry(&request.id)
                .and_modify(|largest| {
                    if request.max_keys > largest.max_keys {
                        *largest = request;
                    }
                })
                .or_insert(request);
        }

        let mut provision = Provision::default();
        for request in distinct.into_values() {
            let reserved = self.records.get(&request.id).map(|record| record.max_keys);
            match reserved {
                Some(reserved) => {
                    provision.extra_keys += u64::from(request.max_keys.saturating_sub(reserved));
                }
                None => {
                    provision.new_generations += 1;
                    provision.extra_keys += u64::from(request.max_keys);
                }
            }
            provision.generations.push(Provisioned {
                request: request.clone(),
                leased: reserved.is_some(),
            });
        }
        provision
    }

    /// Whether `new_generations` and `extra_keys` more stay within `bound`.
    fn fits(&self, bound: StateLimits, new_generations: usize, extra_keys: u64) -> bool {
        let generations = self.records.len() + self.provisional_generations + new_generations;
        let keys = self.reserved_keys + self.provisional_keys + extra_keys;
        generations <= bound.max_generations as usize && keys <= u64::from(bound.max_total_keys)
    }

    fn hold(&mut self, provision: &Provision) {
        self.provisional_generations += provision.new_generations;
        self.provisional_keys += provision.extra_keys;
        for provisioned in provision.generations.iter().filter(|p| p.leased) {
            self.record(&provisioned.request.id).leases += 1;
        }
    }

    fn abandon(&mut self, provision: Provision) {
        self.provisional_generations -= provision.new_generations;
        self.provisional_keys -= provision.extra_keys;
        for provisioned in provision.generations.iter().filter(|p| p.leased) {
            self.record(&provisioned.request.id).leases -= 1;
        }
    }

    fn activate(
        &mut self,
        provision: Provision,
        resized: &mut Vec<Arc<Generation>>,
    ) -> Vec<GenerationId> {
        self.provisional_generations -= provision.new_generations;
        self.provisional_keys -= provision.extra_keys;
        provision
            .generations
            .into_iter()
            .map(|provisioned| {
                let request = provisioned.request;
                match self.records.get_mut(&request.id) {
                    // Created by a request since it was provisioned, which reserved it already.
                    Some(record) if !provisioned.leased => record.leases += 1,
                    Some(_) => {}
                    None => self.insert(&request, 1),
                }
                if let Some(generation) = self.reserve_max_keys(&request) {
                    resized.push(generation);
                }
                request.id
            })
            .collect()
    }

    fn release(&mut self, leases: &[GenerationId]) {
        for id in leases {
            self.record(id).leases -= 1;
        }
    }

    fn insert(&mut self, request: &GenerationRequest, leases: usize) {
        self.reserved_keys += u64::from(request.max_keys);
        let record = Record {
            generation: Arc::new(Generation::new(request)),
            max_keys: request.max_keys,
            leases,
        };
        self.records.insert(request.id.clone(), record);
    }

    /// Reserve the `max_keys` of `request` for its existing generation, returning the
    /// generation if its budgets need resizing.
    fn reserve_max_keys(&mut self, request: &GenerationRequest) -> Option<Arc<Generation>> {
        let record = self
            .records
            .get_mut(&request.id)
            .expect("an activated generation exists");
        if record.max_keys == request.max_keys {
            return None;
        }
        self.reserved_keys =
            self.reserved_keys - u64::from(record.max_keys) + u64::from(request.max_keys);
        record.max_keys = request.max_keys;
        record.generation.set_max_keys(request.max_keys);
        Some(record.generation.clone())
    }

    /// A generation that a lease guarantees exists.
    fn record(&mut self, id: &GenerationId) -> &mut Record {
        self.records
            .get_mut(id)
            .expect("a leased generation is never retired")
    }

    /// Forget every generation that nothing uses and whose spend has refilled.
    fn retire(&mut self, now_us: u64) {
        let mut released = 0;
        self.records.retain(|_, record| {
            let keep = record.in_use(now_us);
            if !keep {
                released += u64::from(record.max_keys);
            }
            keep
        });
        self.reserved_keys -= released;
    }
}
