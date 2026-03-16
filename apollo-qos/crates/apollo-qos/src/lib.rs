//! Quality of Service layers for Apollo platform.
//!
//! Typically, services should use most or all of these layers.
//!
//! - [ConcurrencyLimitLayer] protects the service against excessive request volume
//! - [RateLimitLayer] prevents abusive request volumes by individual clients
//! - [TimeoutLayer] prevents long-running requests clogging up the service's concurrency limit and
//!   RAM usage
//!
//! Other protections that are not yet implemented:
//! - Body size limits, to prevent excess memory usage, especially in the face of decompression bombs
//!
//! # Layer placement
//! Security-critical layers must usually be applied early in your service stack. See the
//! documentation of the individual layers for specific guidance.
//!
//! ```rust
//! // Use the provided shared configuration that supports all security layers
//! use apollo_qos::QosConfig;
//! use apollo_qos::concurrency_limit::ConcurrencyLimitLayer;
//! use apollo_qos::rate_limit::RateLimitKey;
//! use apollo_qos::rate_limit::RateLimitLayer;
//! use apollo_qos::timeout::TimeoutLayer;
//!
//! // A simple example service to protect
//! let service = tower::service_fn(async |req: http::Request<()>| {
//!     Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
//! });
//!
//! let config: QosConfig = apollo_configuration::parse_yaml(r#"
//!     timeout: 30s
//!     concurrency: 500
//!     rate_limit:
//!       limit: 50 # size of the bucket
//!       period: 200ms # refill the bucket by 5 requests per second
//! "#, &Default::default()).expect("it's valid yaml");
//!
//! // This is the recommended order to apply layers in!
//! let service = tower::ServiceBuilder::new()
//!     .option_layer(
//!         config.timeout.as_deref().cloned().map(TimeoutLayer::new),
//!     )
//!     .option_layer(
//!         config.concurrency.map(|config| ConcurrencyLimitLayer::new("server", config)),
//!     )
//!     // Add a rate limiting key to request extensions, required for RateLimitLayer to work
//!     .layer(RateLimitKey::provide(|req: &http::Request<()>| {
//!         client_ip::rightmost_x_forwarded_for(req.headers())
//!             .map(|ip| ip.to_string())
//!     }))
//!     .option_layer(
//!         config.rate_limit.map(|config| RateLimitLayer::new("server", config)),
//!     )
//!     .service(service);
//! ```
//!
//! [ConcurrencyLimitLayer]: crate::concurrency_limit::ConcurrencyLimitLayer
//! [RateLimitLayer]: crate::rate_limit::RateLimitLayer
//! [TimeoutLayer]: crate::timeout::TimeoutLayer

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::num::NonZeroUsize;

use apollo_configuration::configuration;

pub mod concurrency_limit;
mod error;
mod metrics;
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
#[configuration]
pub struct QosConfig {
    /// Enforce a timeout on requests. If requests take longer than this time to process, they will
    /// be cancelled.
    pub timeout: Option<apollo_configuration::types::Duration>,

    /// Limit the amount of requests that can be in-flight at any given time.
    ///
    /// If this many requests are in flight, new incoming requests are rejected.
    pub concurrency: Option<NonZeroUsize>,

    /// Limit the number of requests clients can make per time interval.
    pub rate_limit: Option<rate_limit::RateLimitConfig>,
}
