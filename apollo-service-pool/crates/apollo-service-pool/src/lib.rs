//! Tower layer that lends each request an idle copy of a cloneable service.
//!
//! Many tower layers clone the service beneath them on every call. When that service is a deep
//! stack, each call copies the whole stack. [`PooledLayer`] puts a cheap handle in front of the
//! stack instead: copies are kept for reuse, and a new one is only cloned when every kept copy is
//! busy. Readiness still comes from the service beneath, and requests run concurrently, unlike
//! with a `tower::buffer::Buffer`, which sends every request through one worker task.
//!
//! ```
//! use apollo_service_pool::PooledLayer;
//! use apollo_service_pool::ServicePoolConfig;
//! use tower::ServiceBuilder;
//!
//! let service = ServiceBuilder::new()
//!     .layer(PooledLayer::new("supergraph", &ServicePoolConfig::default()))
//!     .service(tower::service_fn(async |request: u32| {
//!         Ok::<_, std::convert::Infallible>(request * 2)
//!     }));
//! # let _ = service;
//! ```
//!
//! # Configuration
//!
//! ```yaml
//! # Keep up to 8 idle copies per CPU (the default)
//! pool: {}
//!
//! # Keep at most 64 idle copies
//! pool:
//!   max_idle: 64
//! ```
//!
//! # Shared state
//!
//! Every copy in the pool is a separate instance of the service beneath it, so only pool a
//! service whose cross-request state is shared between its clones.
//!
//! - **Safe to pool:** services that keep limits and decisions in state their clones share, such
//!   as apollo-qos's `ConcurrencyLimitLayer`, `RateLimitLayer` and `CircuitBreakerLayer`, tower's
//!   `ConcurrencyLimit`, whose clones draw from one semaphore, and services with no
//!   cross-request state.
//! - **Unsafe to pool:** services whose clone starts with fresh limit state, such as a rate
//!   limiter that keeps its counter in a plain field rather than behind an `Arc`. Beneath the
//!   pool, such a limiter of 100 requests per second allows 100 per second for each copy.
//!
//! The pool cannot tell the two apart, so place per-instance limits above it. Tower's `RateLimit`
//! isn't `Clone`, so it cannot be placed beneath the pool at all.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod layer;
mod service;

pub use config::ServicePoolConfig;
pub use layer::PooledLayer;
pub use service::Pooled;
