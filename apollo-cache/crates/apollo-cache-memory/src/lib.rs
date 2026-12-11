//! In-memory TinyLFU cache tower layer for Apollo platform services.
//!
//! Add a cache to a service stack with [`ServiceBuilderExt::cache_in_memory`]:
//!
//! ```rust
//! # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
//! use apollo_cache_memory::{InMemoryConfig, InMemoryCacheService, ServiceBuilderExt as _};
//! use std::convert::Infallible;
//! use tower::ServiceBuilder;
//!
//! let config = InMemoryConfig::<256>::default();
//!
//! let _svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
//!     .cache_in_memory("my_cache", config)
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, Infallible>(req.to_string())
//!     }));
//! # });
//! ```
//!
//! To share a pre-built cache between two service stacks, use [`InMemoryCacheLayer::with_cache`]:
//!
//! ```rust
//! # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
//! use apollo_cache_memory::{InMemoryCacheLayer, InMemoryCacheService};
//! use std::sync::Arc;
//! use moka::sync::Cache;
//! use tower::ServiceBuilder;
//! use std::convert::Infallible;
//!
//! let cache: Arc<Cache<u32, String>> = Arc::new(Cache::new(256));
//!
//! let _svc1: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
//!     .layer(InMemoryCacheLayer::with_cache("my_cache".to_string(), Arc::clone(&cache)))
//!     .service(tower::service_fn(|req: u32| async move {
//!         Ok::<String, Infallible>(req.to_string())
//!     }));
//! # });
//! ```
//!
//! # Cache key correctness
//!
//! The full request value is used as the cache key. Every input the inner service reads
//! must be part of the request type — if any input arrives out-of-band (shared state,
//! environment, configuration not in the request), the cache may return a stale response.
//! Your `Hash` and `Eq` implementations must cover all fields the inner service reads;
//! deriving both with `#[derive(Hash, PartialEq, Eq)]` satisfies this automatically.
//!
//! # Error handling
//!
//! When the inner service returns an error, that result does **not** enter the cache. Any
//! subsequent call with the same request will go to the inner service.
//! If the inner service responds with errors that are deterministic based on the input, this can be
//! a waste, as it would end up recomputing the same error each time.
//! Sometimes, only _some_ errors are deterministic.
//!
//! A way to deal with this is to use a Result-of-Result. The outer Result is for errors that must
//! not be cached. The inner Result is for errors that can be cached, and its error branch must
//! implement `Clone`.
//!
//! ```rust,no_run
//! use apollo_cache_memory::InMemoryConfig;
//! use apollo_cache_memory::ServiceBuilderExt as _;
//! use tower::ServiceBuilder;
//! use tower::util::BoxCloneService;
//!
//! enum InnerError {
//!     // Errors that should be cached, the error type must be clone:
//!     Cacheable(String),
//!     // Errors that should not be cached, the error type can be anything:
//!     Uncacheable(tower::BoxError),
//! }
//!
//! // A service of String -> String that can return an error.
//! let service: BoxCloneService<String, String, InnerError> = unimplemented!();
//!
//! // You might have to specify the types in several places to help inference!
//! let service = ServiceBuilder::new()
//!     .map_result(|result: Result<_, tower::BoxError>| -> Result<String, InnerError> {
//!         match result {
//!             Ok(Ok(value)) => Ok(value),
//!             Ok(Err(err)) => Err(InnerError::Cacheable(err)),
//!             Err(err) => Err(InnerError::Uncacheable(err)),
//!         }
//!     })
//!     .cache_in_memory::<String, String, _>("my_cache", InMemoryConfig::<512>::default())
//!     .map_result(|result: Result<String, InnerError>| match result {
//!         Ok(value) => Ok(Ok(value)),
//!         Err(InnerError::Cacheable(err)) => Ok(Err(err)),
//!         Err(InnerError::Uncacheable(err)) => Err(err),
//!     })
//!     .service(service);
//! ```

mod builder;
mod config;
mod layer;

pub use builder::ServiceBuilderExt;
pub use config::InMemoryConfig;
pub use layer::{InMemoryCacheLayer, InMemoryCacheService};
