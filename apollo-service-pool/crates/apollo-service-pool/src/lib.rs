//! Tower layer that makes a cloneable service `Sync` without a worker task.
//!
//! A service that must be `Sync` is often wrapped in a `tower::buffer::Buffer`, which sends every
//! request through one worker task. [`PooledLayer`] instead lends each request an idle instance of
//! the service, cloning a new one only when all are busy. Its handle is `Sync` whenever the service
//! is `Send`, requests run concurrently, and readiness comes from the service beneath.
//!
//! Cloning the handle never clones the service, so layers above it that clone per call no longer
//! copy a whole stack each time.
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
//! Each instance is a separate clone, so only pool a service whose clones share their
//! cross-request state.
//!
//! - **Safe:** apollo-qos's `ConcurrencyLimitLayer`, `RateLimitLayer` and `CircuitBreakerLayer`;
//!   tower's `ConcurrencyLimit`, whose clones share one semaphore; and stateless services.
//! - **Unsafe:** services whose clone starts with fresh limit state, most often a rate limiter
//!   that keeps its counter in a plain field rather than behind an `Arc`. Each instance enforces
//!   its own limit. Under light load the pool holds one or two instances and the limit looks
//!   right; at 10 instances, a limit of 100 requests per second allows 1,000.
//!
//! The pool cannot tell these apart, so place per-instance limits above it. Tower's `RateLimit`
//! isn't `Clone`, so it cannot go beneath the pool at all.
//!
//! # Observability
//!
//! Every metric carries `apollo.service_pool.name`, the name passed to [`PooledLayer::new`].
//! Metrics go to the meter provider installed when the layer wraps a service: install it before
//! building the stack, and rebuild the stack after replacing it.
//!
//! | Name | Instrument | Unit | Attributes |
//! |---|---|---|---|
//! | `apollo.service_pool.instance.count` | up-down counter | `{instance}` | `apollo.service_pool.instance.state`: `idle` or `in_use` |
//! | `apollo.service_pool.acquire.duration` | histogram | `s` | `apollo.service_pool.acquire.phase`: `create` or `ready` |
//! | `apollo.service_pool.instance.dropped` | counter | `{instance}` | `apollo.service_pool.instance.drop_reason`: `full`, `abandoned` or `failed` |
//!
//! - `instance.count`: instances that exist, `idle` in the pool or `in_use` by a request not yet
//!   sent.
//! - `acquire.duration`: `create` times making a new instance when none was idle; `ready` times
//!   each request's wait for its instance to become ready, including waits ended by a dropped
//!   request or failed readiness.
//! - `instance.dropped`: instances discarded rather than returned. `full`: the pool already held
//!   `max_idle` idle instances; `abandoned`: the request was dropped between `poll_ready` and
//!   `call`; `failed`: `poll_ready` returned an error.
//!
//! ## Reading the metrics
//!
//! - **Pool misses:** the `phase=create` count over the `phase=ready` count is the share of
//!   requests that found no idle instance. Many misses alongside `full` drops mean `max_idle` is
//!   too low.
//! - **Slow service beneath:** rising `phase=ready` durations mean the service beneath, not the
//!   pool, is holding requests back.
//! - **Multiplied limits:** `instance.count` is how many times a per-instance limit beneath the
//!   pool has been multiplied.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod instruments;
mod layer;
mod service;

pub use config::ServicePoolConfig;
pub use layer::PooledLayer;
pub use service::Pooled;
