//! Rate-limit state shared by every layer built from one [`RateLimitState`].

use crate::rate_limit::config::LimitEntryConfig;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::StateLimits;
use crate::rate_limit::store::ScopedLimitName;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use tokio::time::Instant;

mod configuration;
mod generation;
mod registry;

pub use configuration::ConfigurationLease;
pub use configuration::Reservation;
pub use configuration::ReservationError;
pub(crate) use generation::Generation;
pub(crate) use generation::GenerationRequest;
pub(crate) use registry::CapacityExceeded;
use registry::PerMode;
use registry::Registry;

/// The most generations one mode may retain.
const MAX_GENERATIONS: u32 = 65_536;

/// The most keys one mode may reserve across its local and fallback budgets.
pub(crate) const MAX_TOTAL_KEYS: u32 = 10_000_000;

/// The budgets of an application, shared by every [`RateLimitLayer`] built with a clone of it.
///
/// Create one state when the process starts and pass clones to every layer, including layers
/// rebuilt after a configuration reload. Layers sharing a state share their spent allowance:
/// a limit keeps its budget as long as its name and rate stay the same.
///
/// Before a configuration serves requests, [`reserve`](Self::reserve) the state its limits need
/// and activate the reservation when the configuration takes over. A configuration that does
/// not fit then fails to load, instead of failing its requests, and activating it applies a
/// changed `max_keys` or [`StateLimits`] without losing spent allowance.
///
/// Each distinct limit and rate in a [`Mode`] is a generation, which counts towards that mode's
/// `max_generations`. A local limit or fallback also reserves its `max_keys` from the mode's
/// `max_total_keys`. A request whose limits need a new generation beyond those bounds fails with
/// [`RateLimitError::StateCapacityExceeded`]; existing generations stay usable. A limit a request
/// returns with a different `max_keys` than its generation keeps the generation's bound.
///
/// To make room, the state forgets generations that no request or active configuration uses and
/// whose spent allowance has refilled completely, so a limit that stops being used frees its
/// capacity without losing live spend. Each request that does not fit examines a bounded number
/// of generations, so in a large state that room may take several such requests to appear;
/// [`reserve`](Self::reserve) examines them all.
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
    registry: Mutex<Registry>,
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
        check_limits(limits)?;
        Ok(Self {
            inner: Arc::new(Inner {
                origin: Instant::now(),
                registry: Mutex::new(Registry::new(limits)),
            }),
        })
    }

    /// Reserve the state that a configuration with `limits` and the `configured` limits needs,
    /// before it serves requests.
    ///
    /// List every limit the configuration can return, including each alternative rate an
    /// application may pick for one name. Limits that share a generation reserve it once, with
    /// the largest `max_keys` any of them has. Unchanged limits keep their budgets.
    ///
    /// # Errors
    /// Returns [`ReservationError`] when `limits` or a configured limit is invalid, or when the
    /// configured limits and the state still in use would exceed `limits`. The state is then
    /// unchanged, so the previous configuration keeps serving. State that other configurations
    /// or requests use, or whose spend has not refilled, is never given up to make room.
    ///
    /// # Example
    /// ```rust
    /// use apollo_qos::rate_limit::config::LimitEntryConfig;
    /// use apollo_qos::rate_limit::config::StateLimits;
    /// use apollo_qos::rate_limit::layer::RateLimitState;
    /// use apollo_qos::rate_limit::store::ScopedLimitName;
    ///
    /// let limits = StateLimits {
    ///     max_generations: 1024,
    ///     max_total_keys: 1_000_000,
    /// };
    /// let state = RateLimitState::new(limits)?;
    ///
    /// // On every configuration load:
    /// let name = ScopedLimitName::new("per_client")?;
    /// let per_client: LimitEntryConfig = apollo_configuration::parse_yaml(
    ///     "local: { max: 100, per: 1s, max_keys: 100000 }",
    ///     &Default::default(),
    /// )?;
    /// let reservation = state.reserve(limits, [(&name, &per_client)])?;
    ///
    /// // Build the configuration's layers with `state.clone()`. If that fails, dropping
    /// // `reservation` leaves the state as it was.
    ///
    /// // Once the configuration takes over, keep its lease until it stops serving requests.
    /// let lease = reservation.activate();
    /// # drop(lease);
    /// # Ok::<(), tower::BoxError>(())
    /// ```
    pub fn reserve<'a>(
        &self,
        limits: StateLimits,
        configured: impl IntoIterator<Item = (&'a ScopedLimitName, &'a LimitEntryConfig)>,
    ) -> Result<Reservation, ReservationError> {
        check_limits(limits)?;
        let mut requests = PerMode::<Vec<GenerationRequest>>::default();
        for (name, entry) in configured {
            let generations =
                GenerationRequest::for_limit(name, &entry.limit).map_err(|cause| {
                    ReservationError::InvalidLimit {
                        name: name.clone(),
                        cause,
                    }
                })?;
            requests.get_mut(entry.mode).extend(generations);
        }

        let now_us = self.now_us();
        let pending = self
            .registry()
            .provision(limits, &requests, now_us)
            .map_err(|mode| ReservationError::StateCapacityExceeded { mode })?;
        Ok(Reservation::new(self.clone(), pending))
    }

    /// Microseconds since the state was created, on a clock that never moves backwards.
    pub(crate) fn now_us(&self) -> u64 {
        u64::try_from(self.inner.origin.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    /// Find or create the generations for `requests` in `mode`'s pool.
    ///
    /// Either every generation is available and returned in request order, or nothing changes.
    /// Hold the returned generations while checking them: a generation in use is never retired.
    pub(crate) fn admit(
        &self,
        mode: Mode,
        requests: &[GenerationRequest],
    ) -> Result<Vec<Arc<Generation>>, CapacityExceeded> {
        let now_us = self.now_us();
        self.registry().admit(mode, requests, now_us)
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.inner
            .registry
            .lock()
            .expect("no code panics while holding the registry lock")
    }
}

fn check_limits(limits: StateLimits) -> Result<(), StateLimitsError> {
    if !(1..=MAX_GENERATIONS).contains(&limits.max_generations) {
        return Err(StateLimitsError::MaxGenerations);
    }
    if !(1..=MAX_TOTAL_KEYS).contains(&limits.max_total_keys) {
        return Err(StateLimitsError::MaxTotalKeys);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate_limit::config::GlobalLimitConfig;
    use crate::rate_limit::config::LocalLimitConfig;
    use crate::rate_limit::config::OnUnavailableConfig;
    use crate::rate_limit::config::RateConfig;
    use crate::rate_limit::store::ClientKey;
    use crate::rate_limit::store::ScopedLimitName;
    use std::time::Duration;

    fn limits(max_generations: u32, max_total_keys: u32) -> StateLimits {
        StateLimits {
            max_generations,
            max_total_keys,
        }
    }

    fn per_minute(max: u32) -> RateConfig {
        RateConfig::new(max, Duration::from_secs(60)).unwrap()
    }

    /// A local limit of `max` requests per minute.
    fn local(name: &str, max: u32, max_keys: u32) -> GenerationRequest {
        let config = LocalLimitConfig {
            rate: per_minute(max),
            max_keys,
        };
        GenerationRequest::local(&ScopedLimitName::new(name).unwrap(), &config).unwrap()
    }

    /// A global limit of one request per minute.
    fn global(name: &str) -> GenerationRequest {
        let config = GlobalLimitConfig {
            rate: per_minute(1),
            key_prefix: None,
            on_unavailable: OnUnavailableConfig::Allow,
        };
        GenerationRequest::global(&ScopedLimitName::new(name).unwrap(), &config).unwrap()
    }

    fn client() -> ClientKey {
        ClientKey::new("c").unwrap()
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
    async fn admitting_the_same_identity_shares_its_budgets() {
        let state = RateLimitState::new(limits(4, 100)).unwrap();
        let first = state.admit(Mode::Enforce, &[local("a", 2, 10)]).unwrap();
        assert!(first[0].check(&client(), state.now_us()).is_admitted());

        let again = state.admit(Mode::Enforce, &[local("a", 2, 10)]).unwrap();
        assert!(again[0].check(&client(), state.now_us()).is_admitted());
        assert!(!first[0].check(&client(), state.now_us()).is_admitted());
    }

    #[tokio::test(start_paused = true)]
    async fn modes_have_separate_pools_and_budgets() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let enforced = state.admit(Mode::Enforce, &[local("a", 1, 10)]).unwrap();
        let observed = state.admit(Mode::Observe, &[local("a", 1, 10)]).unwrap();
        assert!(enforced[0].check(&client(), state.now_us()).is_admitted());
        assert!(observed[0].check(&client(), state.now_us()).is_admitted());
    }

    #[test]
    fn a_batch_beyond_the_bounds_changes_nothing() {
        let state = RateLimitState::new(limits(3, 15)).unwrap();
        let _held = state.admit(Mode::Enforce, &[local("a", 1, 10)]).unwrap();

        // Too many keys, then too many generations: neither batch reserves anything.
        let too_many_keys = [local("b", 1, 3), local("c", 1, 3)];
        let too_many_generations = [local("b", 1, 1), local("c", 1, 1), global("d")];
        assert_eq!(
            state.admit(Mode::Enforce, &too_many_keys).err(),
            Some(CapacityExceeded)
        );
        assert_eq!(
            state.admit(Mode::Enforce, &too_many_generations).err(),
            Some(CapacityExceeded)
        );

        // Both bounds still have exactly the room left before the failed batches, and an
        // existing generation needs no more room.
        let _also_held = state
            .admit(Mode::Enforce, &[local("b", 1, 4), local("c", 1, 1)])
            .unwrap();
        assert!(state.admit(Mode::Enforce, &[local("a", 1, 10)]).is_ok());
        assert_eq!(
            state.admit(Mode::Enforce, &[global("d")]).err(),
            Some(CapacityExceeded)
        );
    }

    #[test]
    fn repeated_identities_in_one_batch_reserve_once() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let generations = state
            .admit(Mode::Enforce, &[local("a", 1, 10), local("a", 1, 10)])
            .unwrap();
        assert_eq!(generations.len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn budgets_refill_with_the_clock() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let generation = &state.admit(Mode::Enforce, &[local("a", 1, 10)]).unwrap()[0];
        assert!(generation.check(&client(), state.now_us()).is_admitted());
        assert!(!generation.check(&client(), state.now_us()).is_admitted());

        tokio::time::advance(Duration::from_secs(60)).await;
        assert!(generation.check(&client(), state.now_us()).is_admitted());
    }

    #[tokio::test(start_paused = true)]
    async fn an_unused_generation_is_kept_until_its_spend_refills() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let spent = state.admit(Mode::Enforce, &[local("a", 1, 10)]).unwrap();
        assert!(spent[0].check(&client(), state.now_us()).is_admitted());
        drop(spent);

        // Unused but not yet refilled: another limit cannot take its place, and the limit comes
        // back to the same spent budget.
        tokio::time::advance(Duration::from_secs(59)).await;
        assert!(state.admit(Mode::Enforce, &[local("b", 1, 10)]).is_err());
        let back = state.admit(Mode::Enforce, &[local("a", 1, 10)]).unwrap();
        assert!(!back[0].check(&client(), state.now_us()).is_admitted());
        drop(back);

        // A rejection spends nothing, so the budget refills a minute after its admission, and
        // then its capacity is free.
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(state.admit(Mode::Enforce, &[local("b", 1, 10)]).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_generation_in_use_is_never_retired() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let _in_flight = state.admit(Mode::Enforce, &[global("a")]).unwrap();

        tokio::time::advance(Duration::from_secs(3600)).await;
        assert!(state.admit(Mode::Enforce, &[global("b")]).is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_global_generation_is_kept_until_its_last_possible_spend_refills() {
        let state = RateLimitState::new(limits(1, 10)).unwrap();
        let generation = state.admit(Mode::Enforce, &[global("a")]).unwrap();
        generation[0].spent(state.now_us());
        drop(generation);

        tokio::time::advance(Duration::from_secs(59)).await;
        assert!(state.admit(Mode::Enforce, &[global("b")]).is_err());
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(state.admit(Mode::Enforce, &[global("b")]).is_ok());
    }
}
