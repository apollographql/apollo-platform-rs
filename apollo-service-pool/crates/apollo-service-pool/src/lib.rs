//! Tower layer that lends each request an idle instance of a cloneable service.
//!
//! Many tower layers clone the service beneath them on every call. When that service is a deep
//! stack, each call copies the whole stack. [`PooledLayer`] puts a cheap handle in front of the
//! stack instead: instances are kept for reuse, and a new one is only cloned when every kept
//! instance is busy. Readiness still comes from the service beneath, and requests run
//! concurrently, unlike with a `tower::buffer::Buffer`, which sends every request through one
//! worker task.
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
//! # Keep up to 8 idle instances per CPU (the default)
//! pool: {}
//!
//! # Keep at most 64 idle instances
//! pool:
//!   max_idle: 64
//! ```
//!
//! # Shared state
//!
//! Every instance in the pool is a separate clone of the service beneath it, so only pool a
//! service whose cross-request state is shared between its clones.
//!
//! - **Safe to pool:** services that keep limits and decisions in state their clones share, such
//!   as apollo-qos's `ConcurrencyLimitLayer`, `RateLimitLayer` and `CircuitBreakerLayer`, tower's
//!   `ConcurrencyLimit`, whose clones draw from one semaphore, and services with no
//!   cross-request state.
//! - **Unsafe to pool:** services whose clone starts with fresh limit state, such as a rate
//!   limiter that keeps its counter in a plain field rather than behind an `Arc`. Beneath the
//!   pool, such a limiter of 100 requests per second allows 100 per second for each instance.
//!
//! The pool cannot tell the two apart, so place per-instance limits above it. Tower's `RateLimit`
//! isn't `Clone`, so it cannot be placed beneath the pool at all.
//!
//! # Observability
//!
//! Every metric carries `apollo.service_pool.name`, the name given to [`PooledLayer::new`].
//! Metrics go to the meter provider installed when the layer wraps a service, so install the
//! provider before building the stack, and build the stack again after replacing it.
//!
//! | Name | Instrument | Unit | Attributes |
//! |---|---|---|---|
//! | `apollo.service_pool.instance.count` | up-down counter | `{instance}` | `apollo.service_pool.instance.state`: `idle` or `in_use` |
//! | `apollo.service_pool.acquire.duration` | histogram | `s` | `apollo.service_pool.acquire.phase`: `create` or `ready` |
//! | `apollo.service_pool.instance.dropped` | counter | `{instance}` | `apollo.service_pool.instance.drop_reason`: `full`, `abandoned` or `failed` |
//!
//! - `instance.count` counts the instances that exist: idle in the pool, or lent to a request
//!   that has not yet been sent. With a per-instance limit beneath the pool, it shows how many
//!   times that limit has been multiplied.
//! - `acquire.duration` with `phase=create` times each new instance made because none was idle;
//!   its count over the count of `phase=ready` is the share of requests that missed the pool.
//!   When many requests miss while instances are also dropped as `full`, `max_idle` is too low
//!   for the load. `phase=ready` times every request's wait from getting its instance until the
//!   instance becomes ready, or until the wait ends because the request was dropped or readiness
//!   failed; when it rises, the service beneath is holding requests back, not the pool.
//! - `instance.dropped` counts instances discarded rather than returned: `full` when the pool
//!   already held `max_idle` idle instances, `abandoned` when a request was dropped between
//!   `poll_ready` and `call`, and `failed` when the instance's `poll_ready` returned an error.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod instruments;
mod layer;
mod service;

pub use config::ServicePoolConfig;
pub use layer::PooledLayer;
pub use service::Pooled;
