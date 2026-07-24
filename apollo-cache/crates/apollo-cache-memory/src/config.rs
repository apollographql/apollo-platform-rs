use apollo_configuration::configuration;

/// Configuration for the in-memory cache.
///
/// Pass to [`ServiceBuilderExt::cache_in_memory`](crate::ServiceBuilderExt::cache_in_memory).
#[configuration]
pub struct InMemoryConfig {
    /// Cache name, used as the `cache.name` attribute in telemetry.
    #[config(required)]
    pub name: String,

    /// Maximum number of responses to store.
    ///
    /// When the limit is reached the TinyLFU policy evicts the least valuable entry.
    #[config(default = 512)]
    pub limit: u64,
}
