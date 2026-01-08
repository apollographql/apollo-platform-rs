//! Rate limiter for span/log/metric export.
//!
//! Provides cost protection by limiting export rate and logging dropped items
//! periodically to avoid log spam.

use std::num::NonZeroU32;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use governor::clock::DefaultClock;
use governor::state::{InMemoryState, NotKeyed};
use governor::{Quota, RateLimiter as GovernorRateLimiter};

/// Default interval between drop log messages.
const DEFAULT_LOG_INTERVAL: Duration = Duration::from_secs(60);

/// Rate limiter that tracks dropped items and logs periodically.
///
/// This wraps the `governor` rate limiter and adds:
/// - Drop counting
/// - Periodic logging (to avoid spam)
/// - Statistics for monitoring
pub struct RateLimiter {
    /// The underlying rate limiter.
    limiter: GovernorRateLimiter<NotKeyed, InMemoryState, DefaultClock>,

    /// Name for logging (e.g., "spans", "logs", "metrics").
    name: &'static str,

    /// Max rate for error messages.
    max_rate: u32,

    /// Drops since last log.
    drops_since_last_log: AtomicU64,

    /// Total drops (never reset).
    total_drops: AtomicU64,

    /// Total accepted (never reset).
    total_accepted: AtomicU64,

    /// Last time we logged about drops.
    last_log_time: Mutex<Instant>,

    /// How often to log about drops.
    log_interval: Duration,
}

impl RateLimiter {
    /// Create a new rate limiter.
    ///
    /// # Arguments
    /// - `max_rate`: Maximum items per second
    /// - `name`: Name for logging (e.g., "spans", "logs")
    pub fn new(max_rate: u32, name: &'static str) -> Self {
        let quota = Quota::per_second(NonZeroU32::new(max_rate).unwrap_or(NonZeroU32::MIN));

        Self {
            limiter: GovernorRateLimiter::direct(quota),
            name,
            max_rate,
            drops_since_last_log: AtomicU64::new(0),
            total_drops: AtomicU64::new(0),
            total_accepted: AtomicU64::new(0),
            last_log_time: Mutex::new(Instant::now()),
            log_interval: DEFAULT_LOG_INTERVAL,
        }
    }

    /// Create a rate limiter with custom log interval.
    pub fn with_log_interval(mut self, interval: Duration) -> Self {
        self.log_interval = interval;
        self
    }

    /// Check if an item should be accepted.
    ///
    /// Returns `true` if accepted, `false` if rate limited.
    /// Automatically tracks drops and logs periodically.
    pub fn check(&self) -> bool {
        if self.limiter.check().is_ok() {
            self.total_accepted.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            self.record_drop();
            false
        }
    }

    /// Check multiple items at once.
    ///
    /// Returns the number of items accepted (0 to n).
    /// Items beyond the rate limit are dropped.
    pub fn check_n(&self, n: u32) -> u32 {
        let mut accepted = 0;
        for _ in 0..n {
            if self.check() {
                accepted += 1;
            }
        }
        accepted
    }

    /// Record a drop and potentially log.
    fn record_drop(&self) {
        self.drops_since_last_log.fetch_add(1, Ordering::Relaxed);
        self.total_drops.fetch_add(1, Ordering::Relaxed);
        self.maybe_log_drops();
    }

    /// Log about drops if enough time has passed.
    fn maybe_log_drops(&self) {
        // Try to acquire lock - if contended, skip logging this time
        let Ok(mut last_log) = self.last_log_time.try_lock() else {
            return;
        };

        if last_log.elapsed() >= self.log_interval {
            let drops = self.drops_since_last_log.swap(0, Ordering::Relaxed);
            if drops > 0 {
                log::error!(
                    "Rate limit exceeded: dropped {} {} in the last {:?}. \
                     Current limit: {}/s. Consider increasing max_rate or \
                     investigating high {} volume.",
                    drops,
                    self.name,
                    self.log_interval,
                    self.max_rate,
                    self.name,
                );
            }
            *last_log = Instant::now();
        }
    }

    /// Force a log of current drop stats (e.g., on shutdown).
    pub fn flush_log(&self) {
        let drops = self.drops_since_last_log.swap(0, Ordering::Relaxed);
        if drops > 0 {
            log::warn!(
                "Rate limiter shutting down: dropped {} {} since last log. \
                 Total session drops: {}",
                drops,
                self.name,
                self.total_drops.load(Ordering::Relaxed),
            );
        }
    }

    /// Get current statistics.
    pub fn stats(&self) -> RateLimiterStats {
        RateLimiterStats {
            total_accepted: self.total_accepted.load(Ordering::Relaxed),
            total_drops: self.total_drops.load(Ordering::Relaxed),
            drops_since_last_log: self.drops_since_last_log.load(Ordering::Relaxed),
            max_rate: self.max_rate,
        }
    }
}

/// Statistics from a rate limiter.
#[derive(Debug, Clone)]
pub struct RateLimiterStats {
    /// Total items accepted through the limiter.
    pub total_accepted: u64,
    /// Total items dropped by the limiter.
    pub total_drops: u64,
    /// Drops since the last log message.
    pub drops_since_last_log: u64,
    /// Configured max rate.
    pub max_rate: u32,
}

impl RateLimiterStats {
    /// Calculate the drop rate as a percentage.
    pub fn drop_rate(&self) -> f64 {
        let total = self.total_accepted + self.total_drops;
        if total == 0 {
            0.0
        } else {
            (self.total_drops as f64 / total as f64) * 100.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rate_limiter_accepts_within_limit() {
        let limiter = RateLimiter::new(100, "test");

        // Should accept items within limit
        for _ in 0..50 {
            assert!(limiter.check());
        }

        let stats = limiter.stats();
        assert_eq!(stats.total_accepted, 50);
        assert_eq!(stats.total_drops, 0);
    }

    #[test]
    fn test_rate_limiter_drops_over_limit() {
        // Very low limit to trigger drops
        let limiter = RateLimiter::new(1, "test").with_log_interval(Duration::from_secs(3600)); // Don't log during test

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

        let stats = limiter.stats();
        assert!(stats.total_drops > 0);
    }

    #[test]
    fn test_drop_rate_calculation() {
        let stats = RateLimiterStats {
            total_accepted: 90,
            total_drops: 10,
            drops_since_last_log: 0,
            max_rate: 100,
        };

        assert!((stats.drop_rate() - 10.0).abs() < 0.01);
    }
}
