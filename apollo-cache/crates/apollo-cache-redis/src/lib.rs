//! Redis-backed cache tower layer for Apollo platform services.
//!
//! Parse a [`RedisCacheConfig`] from YAML, call [`build`](RedisCacheConfig::build) to get a
//! [`RedisCache`], then hand it to [`ServiceBuilderExt::cache_in_redis`] along with a key
//! extractor and a value encoder/decoder pair:
//!
//! ```no_run
//! use apollo_cache_redis::{RedisCacheConfig, RedisCacheService, ServiceBuilderExt as _, key_extractors, value_encoders};
//! use tower::ServiceBuilder;
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let parser = apollo_configuration::ConfigParser::<RedisCacheConfig>::builder().build()?;
//! let config = parser.parse_yaml(
//!     r#"
//!     name: my_cache
//!     ttl: 5m
//!     redis:
//!       url: redis://localhost:6379
//!     "#,
//! )?;
//!
//! let cache = config.build().await?;
//!
//! let svc: RedisCacheService<_, _, _, _, _, u32, String> = ServiceBuilder::new()
//!     .cache_in_redis(
//!         "my_cache",
//!         cache,
//!         key_extractors::serialize_sha3,
//!         value_encoders::json_encode,
//!         value_encoders::json_decode,
//!     )
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, std::convert::Infallible>(req.to_string())
//!     }));
//! # Ok(())
//! # }
//! ```
//!
//! The [`Cache`] trait models the key-value backend; implement it for any Redis-shaped store.
//!
//! See [`key_extractors`] for built-in key extraction functions and their correctness guarantees.

mod backend;
mod builder;
mod cache;
mod config;
pub mod key_extractors;
mod layer;
pub mod value_encoders;

pub use backend::RedisCache;
pub use builder::{RedisCacheStack, ServiceBuilderExt};
pub use cache::{Cache, Error};
pub use config::{BuildError, RedisCacheConfig};
pub use layer::{RedisCacheLayer, RedisCacheService};
