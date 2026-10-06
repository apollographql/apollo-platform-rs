//! Reserving a configuration's state before it serves requests.

use crate::rate_limit::config::LimitConfig;
use crate::rate_limit::config::LimitEntryConfig;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::OnUnavailableConfig;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::PolicyError;
use crate::rate_limit::layer::classes::ClassLabels;
use crate::rate_limit::layer::state::RateLimitState;
use crate::rate_limit::layer::state::StateLimitsError;
use crate::rate_limit::layer::state::registry::Leases;
use crate::rate_limit::layer::state::registry::Pending;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::telemetry::state::ConfiguredBudget;

/// Why [`RateLimitState::reserve`] refused a configuration. The state is unchanged.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ReservationError {
    /// The configuration's `state_limits` are outside their ranges.
    #[error(transparent)]
    StateLimits(#[from] StateLimitsError),
    /// A configured limit is invalid.
    #[error("rate limit {name:?} is invalid: {cause}")]
    InvalidLimit {
        /// The limit's name.
        name: ScopedLimitName,
        /// What is invalid.
        cause: PolicyError,
    },
    /// The configured limits of one mode, together with the state other limits still use, need
    /// more than the configuration's `state_limits` allow.
    #[error("the configured {mode:?} rate limits need more state than `state_limits` allow")]
    StateCapacityExceeded {
        /// The mode whose limits do not fit.
        mode: Mode,
    },
}

/// State reserved for a configuration that is not serving requests yet.
///
/// [`activate`](Self::activate) it when the configuration starts serving. Dropping it instead
/// releases the reservation and leaves the state as it was.
#[must_use = "dropping a reservation releases it"]
pub struct Reservation {
    state: RateLimitState,
    pending: Option<Pending>,
    budgets: Vec<ConfiguredBudget>,
}

impl Reservation {
    pub(super) fn new(
        state: RateLimitState,
        pending: Pending,
        budgets: Vec<ConfiguredBudget>,
    ) -> Self {
        Self {
            state,
            pending: Some(pending),
            budgets,
        }
    }

    /// Apply the configuration's `state_limits` and `max_keys`, and keep its limits' budgets
    /// until the returned lease is dropped.
    ///
    /// A limit whose `max_keys` changed keeps its spent budgets under the new bound. A smaller
    /// bound may forget some clients' spent allowance, as when a limit holds more clients than
    /// its `max_keys`. Resizing copies each such limit's retained clients before this returns,
    /// which takes time proportional to their number; requests are checked meanwhile.
    pub fn activate(mut self) -> ConfigurationLease {
        let pending = self.pending.take().expect("a reservation activates once");
        let activation = self.state.registry().activate(pending);
        for generation in &activation.resized {
            generation.resize();
        }
        let configuration = self.state.configure(std::mem::take(&mut self.budgets));
        ConfigurationLease {
            state: self.state.clone(),
            leases: activation.leases,
            configuration,
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            self.state.registry().abandon(pending);
        }
    }
}

/// Keeps an active configuration's budgets, including those it has not used yet.
///
/// Hold it for as long as the configuration serves requests, for example by moving it into the
/// limits callback of the layers built from that configuration. After it is dropped, a budget
/// the configuration used is forgotten only once nothing uses it and its spend has refilled.
#[must_use = "dropping a lease releases the configuration's budgets"]
pub struct ConfigurationLease {
    state: RateLimitState,
    leases: Leases,
    /// Identifies the configuration's budgets on the configured-budget gauges.
    configuration: u64,
}

impl Drop for ConfigurationLease {
    fn drop(&mut self) {
        self.state.forget(self.configuration);
        self.state.registry().release(&self.leases);
    }
}

/// The budgets the configured `entry` can use, as its configured-budget gauges report them.
pub(super) fn budgets(entry: &LimitEntryConfig, classes: &ClassLabels) -> Vec<ConfiguredBudget> {
    let budget = |source, rate: &_| ConfiguredBudget {
        mode: entry.mode,
        classes: classes.clone(),
        source,
        rate: Clone::clone(rate),
    };
    match &entry.limit {
        LimitConfig::Local(local) => vec![budget(DecidedBy::Local, &local.rate)],
        LimitConfig::Global(global) => {
            let mut budgets = vec![budget(DecidedBy::Global, &global.rate)];
            if let OnUnavailableConfig::Local(fallback) = &global.on_unavailable {
                budgets.push(budget(DecidedBy::Fallback, &fallback.rate));
            }
            budgets
        }
    }
}
