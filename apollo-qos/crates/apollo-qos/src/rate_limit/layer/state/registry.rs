//! The bounded registry of generations, one pool per mode.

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

pub(super) struct Registry {
    limits: StateLimits,
    enforce: Pool,
    observe: Pool,
}

impl Registry {
    pub(super) fn new(limits: StateLimits) -> Self {
        Self {
            limits,
            enforce: Pool::default(),
            observe: Pool::default(),
        }
    }

    fn pool(&mut self, mode: Mode) -> &mut Pool {
        match mode {
            Mode::Enforce => &mut self.enforce,
            Mode::Observe => &mut self.observe,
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
        let limits = self.limits;
        self.pool(mode).admit(limits, requests, now_us)
    }
}

#[derive(Default)]
struct Pool {
    records: HashMap<GenerationId, Record>,
    /// The sum of every record's `max_keys`.
    reserved_keys: u64,
}

struct Record {
    /// Cloned for each request that uses the generation, so any other reference is in flight.
    generation: Arc<Generation>,
    /// An existing generation keeps the `max_keys` it was created and reserved with.
    max_keys: u32,
}

impl Record {
    /// Whether forgetting this generation could lose spent allowance or affect a request.
    fn in_use(&mut self, now_us: u64) -> bool {
        // `get_mut` succeeds only without other references, and synchronizes with their release,
        // so the refill time read afterwards includes every spend they recorded.
        Arc::get_mut(&mut self.generation).is_none() || !self.generation.refilled_by(now_us)
    }
}

impl Pool {
    fn admit(
        &mut self,
        limits: StateLimits,
        requests: &[GenerationRequest],
        now_us: u64,
    ) -> Result<Vec<Arc<Generation>>, CapacityExceeded> {
        if !self.fits(limits, requests) {
            self.retire(now_us);
            if !self.fits(limits, requests) {
                return Err(CapacityExceeded);
            }
        }

        for request in requests {
            if !self.records.contains_key(&request.id) {
                self.reserved_keys += u64::from(request.max_keys);
                let record = Record {
                    generation: Arc::new(Generation::new(request)),
                    max_keys: request.max_keys,
                };
                self.records.insert(request.id.clone(), record);
            }
        }
        Ok(requests
            .iter()
            .map(|request| self.records[&request.id].generation.clone())
            .collect())
    }

    /// Whether creating the generations `requests` needs stays within `limits`.
    fn fits(&self, limits: StateLimits, requests: &[GenerationRequest]) -> bool {
        let mut seen = HashSet::new();
        let new: Vec<_> = requests
            .iter()
            .filter(|request| !self.records.contains_key(&request.id) && seen.insert(&request.id))
            .collect();
        let generations = self.records.len() + new.len();
        let keys = self.reserved_keys
            + new
                .iter()
                .map(|request| u64::from(request.max_keys))
                .sum::<u64>();
        generations <= limits.max_generations as usize && keys <= u64::from(limits.max_total_keys)
    }

    /// Forget every generation that no request uses and whose spend has refilled.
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
