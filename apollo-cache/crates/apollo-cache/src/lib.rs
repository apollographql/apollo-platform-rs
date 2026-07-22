//! Tower-based multi-tier caching for Apollo platform services.
//!
//! Compose cache backends as tower layers to build a multi-tier cache stack. Use [`Cache`] to
//! implement a custom backend and [`ServiceBuilderExt::cache`] to add it to a service chain.
//! Built-in backends are provided by `apollo-cache-memory` and `apollo-cache-redis`.
//!
//! # Cache key correctness
//!
//! Every request type used with a cache layer must implement [`Hash`](std::hash::Hash). This is
//! enforced by [`Cache::Request`]. The cache key is derived from the full request value, so the
//! inner service can only observe data that is part of the key — the cache result is always
//! consistent with what the inner service would return for that exact request.
//!
//! **This guarantee breaks if any data the inner service uses is not part of the request type.**
//! Configuration values, context that arrives out-of-band, or mutable shared state all represent
//! inputs the cache cannot see. Include such data in the request type, or incorporate it into a
//! key prefix when constructing the cache (see `apollo-cache-redis` for the `key_prefix` option).

mod builder;
mod cache;
mod config;
mod layer;

pub use builder::ServiceBuilderExt;
pub use cache::Cache;
pub use config::CacheConfig;
pub use layer::{CacheLayer, CacheService};
