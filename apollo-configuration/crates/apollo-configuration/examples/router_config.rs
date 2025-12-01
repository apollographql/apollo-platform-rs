use apollo_configuration::configuration;
use apollo_configuration::Overridable;
use std::num::NonZeroUsize;

/// Router level Automatic Persisted Queries (APQ) configuration
#[configuration]
pub struct ApqRouterConfig {
    pub cache: CacheConfig,
}

/// Subgraph level Automatic Persisted Queries (APQ) configuration
#[configuration]
pub struct ApqSubgraphConfig {
    /// Enable
    pub enabled: bool,
}

/// Automatic Persisted Queries (APQ) configuration
#[configuration]
pub struct ApqConfig {
    /// Activates Automatic Persisted Queries (enabled by default)
    pub enabled: bool,
    pub router: ApqRouterConfig,
    pub subgraph: Overridable<ApqSubgraphConfig>,
}

#[configuration]
pub struct CacheConfig {
    /// Configures the in memory cache (always active)
    pub in_memory: InMemoryCacheConfig,
    // /// Configures and activates the Redis cache
    // pub(crate) redis: Option<RedisCache>,
}

#[configuration]
/// In memory cache configuration
pub struct InMemoryCacheConfig {
    /// Number of entries in the Least Recently Used cache
    #[config(default = NonZeroUsize::new(500).unwrap())]
    pub limit: NonZeroUsize,
}

#[configuration]
pub struct RouterConfiguration {
    /// Configures automatic persisted queries
    pub apq: ApqConfig,
}

pub fn main() {}
