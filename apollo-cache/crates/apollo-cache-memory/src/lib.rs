//! In-memory LRU cache tower layer for Apollo platform services.
//!
//! Add a cache to a service stack with [`ServiceBuilderExt::cache_in_memory`]:
//!
//! ```rust,no_run
//! use apollo_cache_memory::{InMemoryConfig, ServiceBuilderExt as _};
//! use tower::ServiceBuilder;
//!
//! # async fn example<S>(inner: S)
//! # where
//! #   S: tower::Service<u32, Response = String> + Clone + Send + 'static,
//! #   S::Future: Send + 'static,
//! #   S::Error: Send + 'static,
//! # {
//! let config = InMemoryConfig {
//!     name: "my_cache".to_string(),
//!     limit: 512,
//! };
//!
//! let svc = ServiceBuilder::new()
//!     .cache_in_memory(config)
//!     .service(inner);
//! # }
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
