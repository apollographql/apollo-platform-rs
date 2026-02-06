//! Rate limiter for span/log/metric export.
//!
//! Provides cost protection by limiting export rate and emitting metrics
//! for monitoring dropped items.

use std::num::NonZeroU32;

use governor::clock::DefaultClock;
use governor::state::{InMemoryState, NotKeyed};
use governor::{Quota, RateLimiter as GovernorRateLimiter};
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;

/// Rate limiter that emits metrics for processed items.
///
/// Wraps `governor` and increments a counter for each item with a `status`
/// attribute indicating whether it was accepted or dropped.
pub(crate) struct RateLimiter {
    limiter: GovernorRateLimiter<NotKeyed, InMemoryState, DefaultClock>,
    max_rate: u32,
    counter: Counter<u64>,
    accepted_attributes: Vec<KeyValue>,
    dropped_attributes: Vec<KeyValue>,
}

impl RateLimiter {
    /// `attributes` are the base attributes; `status` is added automatically.
    pub(crate) fn new(max_rate: u32, counter: Counter<u64>, attributes: Vec<KeyValue>) -> Self {
        let quota = Quota::per_second(NonZeroU32::new(max_rate).unwrap_or(NonZeroU32::MIN));

        let mut accepted_attributes = attributes.clone();
        accepted_attributes.push(KeyValue::new("status", "accepted"));

        let mut dropped_attributes = attributes;
        dropped_attributes.push(KeyValue::new("status", "dropped"));

        Self {
            limiter: GovernorRateLimiter::direct(quota),
            max_rate,
            counter,
            accepted_attributes,
            dropped_attributes,
        }
    }

    pub fn max_rate(&self) -> u32 {
        self.max_rate
    }

    /// Returns `true` if accepted, `false` if dropped. Increments the counter.
    pub fn check(&self) -> bool {
        if self.limiter.check().is_ok() {
            self.counter.add(1, &self.accepted_attributes);
            true
        } else {
            self.counter.add(1, &self.dropped_attributes);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    use opentelemetry::global;

    fn create_test_limiter(max_rate: u32, exporter: &'static str) -> RateLimiter {
        let meter = global::meter_provider().meter("test");
        let counter = meter
            .u64_counter("apollo.otel.rate_limiter_processor.test.processed")
            .build();
        let attributes = vec![KeyValue::new("exporter", exporter)];
        RateLimiter::new(max_rate, counter, attributes)
    }

    #[test]
    fn test_rate_limiter_accepts_within_limit() {
        let ctx = TelemetryContext::new();
        let limiter = create_test_limiter(100, "test_exporter");

        // Should accept items within limit
        for _ in 0..50 {
            assert!(limiter.check());
        }

        // Should have recorded accepted items
        assert_metric!(
            ctx,
            "apollo.otel.rate_limiter_processor.test.processed",
            "exporter" = "test_exporter",
            "status" = "accepted"
        );
    }

    #[test]
    fn test_rate_limiter_drops_over_limit() {
        let ctx = TelemetryContext::new();
        let limiter = create_test_limiter(1, "test_exporter");

        // First one should succeed
        assert!(limiter.check());

        // Immediately trying more should fail (no time to replenish)
        let mut drops = 0;
        for _ in 0..10 {
            if !limiter.check() {
                drops += 1;
            }
        }

        assert!(drops > 0, "Should have dropped some items");

        // Verify metrics were recorded with correct attributes
        assert_metric!(
            ctx,
            "apollo.otel.rate_limiter_processor.test.processed",
            "exporter" = "test_exporter",
            "status" = "accepted"
        );
        assert_metric!(
            ctx,
            "apollo.otel.rate_limiter_processor.test.processed",
            "exporter" = "test_exporter",
            "status" = "dropped"
        );
    }
}
