//! In-memory TinyLFU cache tower layer for Apollo platform services.
//!
//! Add a cache to a service stack with [`ServiceBuilderExt::cache_in_memory`]:
//!
//! ```rust
//! use apollo_cache_memory::{InMemoryConfig, InMemoryCacheService, ServiceBuilderExt as _};
//! use std::convert::Infallible;
//! use tower::ServiceBuilder;
//!
//! let config = InMemoryConfig::<256> {
//!     name: "my_cache".to_string(),
//!     limit: None,
//! };
//!
//! let _svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
//!     .cache_in_memory(config)
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, Infallible>(req.to_string())
//!     }));
//! ```
//!
//! # Cache key correctness
//!
//! The full request value is used as the cache key. Every input the inner service reads
//! must be part of the request type — if any input arrives out-of-band (shared state,
//! environment, configuration not in the request), the cache may return a stale response.
//! Your `Hash` and `Eq` implementations must cover all fields the inner service reads;
//! deriving both with `#[derive(Hash, PartialEq, Eq)]` satisfies this automatically.

mod builder;
mod config;
mod layer;

pub use builder::ServiceBuilderExt;
pub use config::InMemoryConfig;
pub use layer::{InMemoryCacheLayer, InMemoryCacheService};
