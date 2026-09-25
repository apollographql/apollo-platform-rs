use apollo_configuration::configuration;
use apollo_configuration::types::Duration;
use apollo_errors::Error as ApolloError;
use apollo_errors::miette;
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig as ClientRedisConfig;

use crate::backend::{RedisCache, build_key_prefix};

/// Configuration for a Redis-backed cache layer.
///
/// Use [`build`](Self::build) to construct a [`RedisCache`] ready to pass to
/// [`RedisCacheLayer::new`](crate::RedisCacheLayer::new) or
/// [`ServiceBuilderExt::cache_in_redis`](crate::ServiceBuilderExt::cache_in_redis).
///
/// # Example
///
/// ```no_run
/// use apollo_cache_redis::{RedisCacheConfig, RedisCacheService, key_extractors, value_encoders};
/// use apollo_cache_redis::ServiceBuilderExt as _;
/// use tower::ServiceBuilder;
/// use std::convert::Infallible;
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let parser = apollo_configuration::ConfigParser::<RedisCacheConfig>::builder().build()?;
/// let config = parser.parse_yaml(
///     r#"
///     name: my_cache
///     ttl: 5m
///     redis:
///       url: redis://localhost:6379
///     "#,
/// )?;
///
/// let cache = config.build().await?;
///
/// let _svc: RedisCacheService<_, _, _, _, _, u32, String> = ServiceBuilder::new()
///     .cache_in_redis(
///         "my_cache",
///         cache,
///         key_extractors::serialize_sha3,
///         value_encoders::json_encode,
///         value_encoders::json_decode,
///     )
///     .service(tower::service_fn(|req: u32| async move {
///         Ok::<String, Infallible>(req.to_string())
///     }));
/// # Ok(())
/// # }
/// ```
#[configuration]
pub struct RedisCacheConfig {
    /// A name for this cache, reported as the `cache.name` telemetry attribute.
    pub name: String,

    /// How long cached entries live before Redis evicts them.
    #[config(default = "1h".parse().unwrap())]
    pub ttl: Duration,

    /// Namespace prepended to every cache key, separating entries from other caches that
    /// share the same Redis instance.
    pub namespace: Option<String>,

    /// Additional prefix inserted after the namespace, useful for versioning cache entries
    /// without flushing the entire namespace.
    pub key_prefix: Option<String>,

    /// Reset the TTL on every cache hit, keeping frequently-accessed entries alive.
    #[config(default = true)]
    pub reset_ttl_on_get: bool,

    /// Return an error from [`build`](Self::build) when Redis is unreachable rather than
    /// deferring the failure to the first cache operation.
    #[config(default = false)]
    pub required_to_start: bool,

    /// Connection configuration for the Redis backend.
    pub redis: ClientRedisConfig,
}

/// Errors returned by [`RedisCacheConfig::build`].
#[derive(Debug, ApolloError, miette::Diagnostic)]
#[non_exhaustive]
pub enum BuildError {
    /// The Redis client could not be created from the supplied configuration.
    #[error("invalid Redis client configuration")]
    #[diagnostic(code(apollo::cache::redis::config))]
    Client {
        /// The underlying Redis error.
        #[source]
        source: apollo_redis_client::redis::RedisError,
    },

    /// Redis was unreachable when `required_to_start` is `true`.
    #[error("Redis is unreachable")]
    #[diagnostic(code(apollo::cache::redis::unreachable))]
    Unreachable {
        /// The underlying pool error.
        #[source]
        source: apollo_redis_client::PoolError,
    },

    /// The configured TTL is less than one second.
    ///
    /// Redis `SET … EX` and `EXPIRE` require a whole-second argument of at least 1.
    /// A sub-second value would truncate to 0 and cause a Redis protocol error on the
    /// first cache write.
    #[error("ttl must be at least 1 second, got {ttl_millis}ms")]
    #[diagnostic(code(apollo::cache::redis::ttl))]
    TtlTooShort {
        /// The configured TTL in milliseconds.
        ttl_millis: u128,
    },
}

impl RedisCacheConfig {
    /// Build a [`RedisCache`] from this configuration.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError::TtlTooShort`] if `ttl` is less than one second,
    /// [`BuildError::Client`] if the Redis client configuration is invalid, or
    /// [`BuildError::Unreachable`] when `required_to_start` is `true` and Redis is
    /// unreachable.
    pub async fn build(self) -> Result<RedisCache, BuildError> {
        // Redis SET … EX and EXPIRE only accept whole-second TTLs of at least 1.
        // Catch sub-second values here so the failure is immediate and actionable
        // rather than surfacing as a Redis protocol error on the first cache write.
        if self.ttl.as_secs() == 0 {
            return Err(BuildError::TtlTooShort {
                ttl_millis: self.ttl.as_millis(),
            });
        }

        let client =
            RedisClient::new(self.redis).map_err(|source| BuildError::Client { source })?;

        if self.required_to_start {
            client
                .get()
                .await
                .map_err(|source| BuildError::Unreachable { source })?;
        }

        let key_prefix = build_key_prefix(
            self.namespace.as_deref(),
            &self.name,
            self.key_prefix.as_deref(),
        );

        Ok(RedisCache::new(
            self.name,
            client,
            self.ttl.as_secs(),
            self.reset_ttl_on_get,
            key_prefix,
        ))
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ConfigParser;
    use indoc::indoc;

    use super::*;

    #[test]
    fn parse_minimal_config() {
        let config = ConfigParser::<RedisCacheConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                name: my_cache
                ttl: 30s
                redis:
                  url: redis://localhost:6379
            "#})
            .expect("should parse");

        assert_eq!(config.name, "my_cache");
        assert_eq!(config.ttl.as_secs(), 30);
        assert!(config.reset_ttl_on_get, "reset_ttl_on_get defaults to true");
        assert!(
            !config.required_to_start,
            "required_to_start defaults to false"
        );
        assert!(config.namespace.is_none());
        assert!(config.key_prefix.is_none());
    }

    #[test]
    fn parse_full_config() {
        let config = ConfigParser::<RedisCacheConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                name: query_cache
                ttl: 5m
                namespace: myapp
                key_prefix: v2
                reset_ttl_on_get: false
                required_to_start: true
                redis:
                  url: redis://redis.internal:6379
            "#})
            .expect("should parse");

        assert_eq!(config.name, "query_cache");
        assert_eq!(config.ttl.as_secs(), 300);
        assert_eq!(config.namespace.as_deref(), Some("myapp"));
        assert_eq!(config.key_prefix.as_deref(), Some("v2"));
        assert!(!config.reset_ttl_on_get);
        assert!(config.required_to_start);
    }

    #[tokio::test]
    async fn build_rejects_sub_second_ttl() {
        let config = ConfigParser::<RedisCacheConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                name: my_cache
                ttl: 500ms
                redis:
                  url: redis://localhost:6379
            "#})
            .expect("should parse");

        assert!(
            matches!(
                config.build().await,
                Err(BuildError::TtlTooShort { ttl_millis: 500 })
            ),
            "expected TtlTooShort(500ms)"
        );
    }
}
