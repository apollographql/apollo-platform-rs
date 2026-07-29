//! Redis-backed cache tower layer for Apollo platform services.

mod builder;
mod cache;
pub mod key_extractors;
mod layer;
mod metrics;

pub use builder::ServiceBuilderExt;
pub use cache::{Cache, Error};
pub use layer::{RedisCacheLayer, RedisCacheService};
