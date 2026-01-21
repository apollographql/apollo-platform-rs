//! Quality of Service layers for Apollo platform.
//!
//! This crate provides service protection layers:
//! - Timeout - enforce time limits on service calls
//! - Retry - automatic retries with exponential backoff
//! - Rate Limiting - token bucket rate limiting
//! - Concurrency Limiting - limit concurrent requests
//! - Body Size Limit - prevent decompression bombs

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::{num::NonZeroUsize, time::Duration};

pub mod concurrency_limit;
pub mod rate_limit;
mod response;
pub mod timeout;

/// Retry layer - automatic retries with backoff
pub mod retry {
    // TODO: Implement retry layer with exponential backoff
}

/// Body size limit layer - prevent decompression bombs
pub mod body_size {
    // TODO: Implement body size limiting
}

/// Configuration for quality of service.
// XXX: We should recommend something for overrides here. For ex for the router maybe you'd want
//
// qos:
//   global: { timeout: 30s }
//   overrides:
//     subgraph_name:
//       timeout: 60s
//
// Obviously the overrides should be merged into the global defaults...
pub struct QosConfig {
    /// Enforce a timeout on requests. If requests take longer than this time to process, they will
    /// be cancelled.
    pub timeout: Option<Duration>,

    /// Limit the amount of requests that can be in-flight at any given time.
    ///
    /// If this many requests are in flight, new incoming requests are rejected.
    pub concurrency: Option<NonZeroUsize>,

    /// Limit the number of requests clients can make per time interval.
    pub rate_limit: Option<rate_limit::RateLimitConfig>,
}

// XXX: this should become a QosLayer or so that ppl can use when stacking them all together is
// fine.
//
// That will need guidance on when having all QoS stacked together is okay vs. when it is not.
fn qos_layer_wishlist<Body: 'static>(config: QosConfig) {
    tower::ServiceBuilder::new()
        .option_layer(config.timeout.map(timeout::TimeoutLayer::new))
        // What's the correct order here?
        // I think Concurrency should be before RateLimit, because the rate limit layer consumes a
        // token for a long time. If RateLimit is first, then it would consume tokens even if the
        // request would be blocked by the concurrency limit.
        .option_layer(
            config
                .concurrency
                .map(|limit| concurrency_limit::ConcurrencyLimitLayer::new(limit.get())),
        )
        .option_layer(
            config
                .rate_limit
                .map(rate_limit::RateLimitLayer::<_, Body>::by_proxied_ip),
        );
}
