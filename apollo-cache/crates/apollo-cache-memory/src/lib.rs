//! In-memory TinyLFU cache tower layer for Apollo platform services.
//!
//! Add a cache to a service stack with [`ServiceBuilderExt::cache_in_memory`]:
//!
//! ```rust
//! use apollo_cache_memory::{InMemoryConfig, ServiceBuilderExt as _};
//! use std::convert::Infallible;
//! use tower::ServiceBuilder;
//!
//! let config = InMemoryConfig {
//!     name: "my_cache".to_string(),
//!     limit: 512,
//! };
//!
//! let _svc = ServiceBuilder::new()
//!     .cache_in_memory::<String>(config)
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, Infallible>(req.to_string())
//!     }));
//! ```
//!
//! # Cache key correctness
//!
//! The cache key is derived by hashing the full request value. Every input the inner
//! service uses must be part of the request type — if any input arrives out-of-band
//! (shared state, environment, configuration not in the request), the cache may return
//! a stale response. Your `Hash` implementation must include all fields the inner
//! service reads; deriving it with `#[derive(Hash)]` satisfies this automatically.

mod builder;
mod config;
mod layer;

pub use builder::ServiceBuilderExt;
pub use config::InMemoryConfig;
pub use layer::{InMemoryCacheLayer, InMemoryCacheService};
