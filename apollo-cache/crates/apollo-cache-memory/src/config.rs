use apollo_configuration::configuration;

/// Configuration for the in-memory cache.
///
/// The const generic `DEFAULT_LIMIT` sets the default value for [`limit`](InMemoryConfig::limit)
/// when it is not provided in configuration. Define a type alias with the appropriate default
/// for your service:
///
/// ```rust
/// use apollo_cache_memory::InMemoryConfig;
///
/// // 256 entries by default, overridable from YAML.
/// type QueryPlanCacheConfig = InMemoryConfig<256>;
/// ```
#[configuration]
#[schemars(description = "Configuration for the in-memory cache.")]
pub struct InMemoryConfig<const DEFAULT_LIMIT: u64> {
    /// Maximum number of responses to keep in the cache.
    #[config(default = DEFAULT_LIMIT)]
    pub limit: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_snapshot() {
        let schema = schemars::schema_for!(InMemoryConfig<256>);
        insta::assert_json_snapshot!(schema);
    }
}
