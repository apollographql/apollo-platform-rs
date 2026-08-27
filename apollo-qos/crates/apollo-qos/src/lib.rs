//! Quality of Service layers for Apollo platform.
//!
//! Typically, services should use most or all of these layers.
//!
//! - [BodySizeLimitLayer] caps the byte size of incoming request bodies, protecting the service
//!   against excessive memory usage and decompression bombs
//! - [RequestBodyReadTimeoutLayer] detects stalled request body uploads and responds with 408
//! - [ResponseBodyReadTimeoutLayer] detects stalled response body downloads from an upstream
//! - [ConcurrencyLimitLayer] protects the service against excessive request volume
//! - [RateLimitLayer] prevents abusive request volumes by individual clients
//! - [TimeoutLayer] prevents long-running requests clogging up the service's concurrency limit and
//!   RAM usage
//!
//! [CircuitBreakerLayer] sits outside this set: it protects the calls a service *makes*, so it
//! goes on the client stack for each dependency and is configured per dependency rather than
//! through [QosConfig].
//!
//! # Layer placement
//! Security-critical layers must usually be applied early in your service stack. See the
//! documentation of the individual layers for specific guidance.
//!
//! ```rust
//! // Use the provided shared configuration that supports all security layers
//! use apollo_qos::QosConfig;
//! use apollo_qos::body_read_timeout::RequestBodyReadTimeoutLayer;
//! use apollo_qos::body_read_timeout::TimedBody;
//! use apollo_qos::body_size::BodySizeLimitLayer;
//! use apollo_qos::body_size::LimitedBody;
//! use apollo_qos::concurrency_limit::ConcurrencyLimitLayer;
//! use apollo_qos::rate_limit::RateLimitKey;
//! use apollo_qos::rate_limit::RateLimitLayer;
//! use apollo_qos::timeout::TimeoutLayer;
//! use bytes::Bytes;
//! use http_body_util::Full;
//!
//! // A simple example service to protect. The outermost layers wrap the body, so the inner
//! // service receives `Request<TimedBody<LimitedBody<_>>>`.
//! let service = tower::service_fn(
//!     async |_req: http::Request<TimedBody<LimitedBody<Full<Bytes>>>>| {
//!         Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
//!     },
//! );
//!
//! let config: QosConfig = apollo_configuration::parse_yaml(r#"
//!     body_size_limit: 1048576 # 1 MiB
//!     request_read_timeout:
//!       per_chunk: 5s
//!       total: 60s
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
//!         config.body_size_limit.map(|config| BodySizeLimitLayer::new("server", config)),
//!     )
//!     .option_layer(
//!         config.request_read_timeout.map(|config| RequestBodyReadTimeoutLayer::new(
//!             config.per_chunk.as_deref().copied(),
//!             config.total.as_deref().copied(),
//!         )),
//!     )
//!     .option_layer(
//!         config.timeout.as_deref().cloned().map(TimeoutLayer::new),
//!     )
//!     .option_layer(
//!         config.concurrency.map(|config| ConcurrencyLimitLayer::new("server", config)),
//!     )
//!     // Add a rate limiting key to request extensions, required for RateLimitLayer to work
//!     .layer(RateLimitKey::provide(|req: &http::Request<TimedBody<LimitedBody<Full<Bytes>>>>| {
//!         client_ip::rightmost_x_forwarded_for(req.headers())
//!             .map(|ip| ip.to_string())
//!     }))
//!     .option_layer(
//!         config.rate_limit.map(|config| RateLimitLayer::new("server", config)),
//!     )
//!     .service(service);
//! ```
//!
//! [BodySizeLimitLayer]: crate::body_size::BodySizeLimitLayer
//! [RequestBodyReadTimeoutLayer]: crate::body_read_timeout::RequestBodyReadTimeoutLayer
//! [ResponseBodyReadTimeoutLayer]: crate::body_read_timeout::ResponseBodyReadTimeoutLayer
//! [CircuitBreakerLayer]: crate::circuit_breaker::CircuitBreakerLayer
//! [ConcurrencyLimitLayer]: crate::concurrency_limit::ConcurrencyLimitLayer
//! [RateLimitLayer]: crate::rate_limit::RateLimitLayer
//! [TimeoutLayer]: crate::timeout::TimeoutLayer

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::num::NonZeroUsize;

use apollo_configuration::configuration;

pub mod body_read_timeout;
pub mod body_size;
pub mod circuit_breaker;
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
    /// Reject incoming requests whose body exceeds this many bytes with `413 Payload Too Large`.
    ///
    /// The byte count is the inclusive upper bound: a body of exactly this size is allowed,
    /// one byte more is rejected.
    pub body_size_limit: Option<u64>,

    /// Enforce read deadlines on incoming request bodies, responding with `408 Request Timeout`
    /// when a deadline fires.
    pub request_read_timeout: Option<body_read_timeout::ReadTimeoutConfig>,

    /// Enforce read deadlines on response bodies from an upstream, returning an error from
    /// the body when a deadline fires.
    pub response_read_timeout: Option<body_read_timeout::ReadTimeoutConfig>,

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
