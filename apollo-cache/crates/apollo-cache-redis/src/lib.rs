//! Redis-backed cache tower layer for Apollo platform services.
//!
//! Add a cache to a service stack with [`ServiceBuilderExt::cache_in_redis`], supplying a
//! key extractor and a value encoder/decoder pair:
//!
//! ```
//! use apollo_cache_redis::{
//!     Cache, Error, RedisCacheService, ServiceBuilderExt as _, key_extractors, value_encoders,
//! };
//! use std::convert::Infallible;
//! use tower::ServiceBuilder;
//!
//! # struct MyCache;
//! # impl Cache for MyCache {
//! #     async fn get(&self, _: &[u8]) -> Result<Option<Vec<u8>>, Error> { Ok(None) }
//! #     async fn set(&self, _: &[u8], _: Vec<u8>) -> Result<(), Error> { Ok(()) }
//! # }
//! # let cache = MyCache;
//! let _svc: RedisCacheService<MyCache, _, _, _, _, u32, String> = ServiceBuilder::new()
//!     .cache_in_redis(
//!         cache,
//!         key_extractors::serialize_sha3,
//!         value_encoders::json_encode,
//!         value_encoders::json_decode,
//!         "my_cache",
//!     )
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, Infallible>(req.to_string())
//!     }));
//! ```
//!
//! The [`Cache`] trait models the key-value backend; implement it for any Redis-shaped store.
//!
//! # Cache key correctness
//!
//! The key extractor's coverage of the request is the cache's correctness guarantee. The
//! [`key_extractors`] built-ins serialize the request via `serde` and cover every
//! `Serialize` field automatically. When a field is added to the request struct, consider
//! whether a custom extractor should be updated to include it — a field that affects the
//! response but is missing from the extractor causes stale cache hits.

mod builder;
mod cache;
pub mod key_extractors;
mod layer;
pub mod value_encoders;

pub use builder::{RedisCacheStack, ServiceBuilderExt};
pub use cache::{Cache, Error};
pub use layer::{RedisCacheLayer, RedisCacheService};
