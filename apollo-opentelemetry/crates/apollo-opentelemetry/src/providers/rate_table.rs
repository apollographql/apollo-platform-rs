//! Per-service sampling rate table.
//!
//! Rates expire after 60 seconds without a successful update; the sampler falls
//! back to its base rate when the table is empty or expired.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// Default rate key returned by the Datadog agent for services not listed
/// individually. The format mirrors the agent's `service:,env:` convention.
const DEFAULT_KEY: &str = "service:,env:";

/// Time-to-live for rate entries. Rates that were not refreshed within this
/// window are treated as absent and the sampler falls back to its base rate.
const RATE_TTL: Duration = Duration::from_secs(60);

/// Shared per-service sampling rate table.
///
/// Call [`RateTable::update`] on each successful agent response and
/// [`RateTable::rate_for_service`] in the sampler.
#[derive(Debug, Default)]
pub(crate) struct RateTable {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    rates: HashMap<String, f64>,
    updated_at: Option<Instant>,
}

impl RateTable {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Replace the current rates with `rates` and reset the TTL clock.
    pub(crate) fn update(&self, rates: HashMap<String, f64>) {
        let mut inner = self.inner.lock();
        inner.rates = rates;
        inner.updated_at = Some(Instant::now());
    }

    /// Return the sampling rate for `service`, or `None` if the table is empty
    /// or the last update was more than 60 seconds ago.
    pub(crate) fn rate_for_service(&self, service: &str) -> Option<f64> {
        let inner = self.inner.lock();
        let fresh = inner
            .updated_at
            .map(|t| t.elapsed() < RATE_TTL)
            .unwrap_or(false);
        if !fresh {
            return None;
        }
        // Try the service-specific key first, then the agent's catch-all default.
        let specific = format!("service:{service},env:");
        inner
            .rates
            .get(&specific)
            .or_else(|| inner.rates.get(DEFAULT_KEY))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn returns_none_when_empty() {
        let table = RateTable::new();
        assert!(table.rate_for_service("myapp").is_none());
    }

    #[test]
    fn returns_service_specific_rate() {
        let table = RateTable::new();
        let mut rates = HashMap::new();
        rates.insert("service:myapp,env:".to_string(), 0.5);
        table.update(rates);
        assert_eq!(table.rate_for_service("myapp"), Some(0.5));
    }

    #[test]
    fn falls_back_to_default_key() {
        let table = RateTable::new();
        let mut rates = HashMap::new();
        rates.insert(DEFAULT_KEY.to_string(), 0.25);
        table.update(rates);
        // Service not listed — should get default rate.
        assert_eq!(table.rate_for_service("unknown"), Some(0.25));
    }

    #[test]
    fn prefers_specific_over_default() {
        let table = RateTable::new();
        let mut rates = HashMap::new();
        rates.insert("service:myapp,env:".to_string(), 0.8);
        rates.insert(DEFAULT_KEY.to_string(), 0.1);
        table.update(rates);
        assert_eq!(table.rate_for_service("myapp"), Some(0.8));
        assert_eq!(table.rate_for_service("other"), Some(0.1));
    }

    #[test]
    fn replaces_rates_on_update() {
        let table = RateTable::new();
        let mut r1 = HashMap::new();
        r1.insert("service:a,env:".to_string(), 1.0);
        table.update(r1);
        assert_eq!(table.rate_for_service("a"), Some(1.0));

        let mut r2 = HashMap::new();
        r2.insert("service:b,env:".to_string(), 0.5);
        table.update(r2);
        // "a" is gone; "b" is present.
        assert!(table.rate_for_service("a").is_none());
        assert_eq!(table.rate_for_service("b"), Some(0.5));
    }
}
