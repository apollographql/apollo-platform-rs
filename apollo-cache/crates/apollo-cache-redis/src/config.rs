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
    use miette::Diagnostic;

    use super::*;

    #[test]
    fn rejects_invalid_redis_configuration() -> Result<(), Box<dyn std::error::Error>> {
        let parser = ConfigParser::<RedisCacheConfig>::builder().build()?;
        for (yaml, value, message) in [
            (
                indoc! {"
                name: my_cache
                redis: { connection_timeout: 0s, response_timeout: 1s }
            "},
                "0s",
                "connection_timeout must be greater than zero",
            ),
            (
                indoc! {"
                name: my_cache
                redis: { response_timeout: 0s, connection_timeout: 1s }
            "},
                "0s",
                "response_timeout must be greater than zero",
            ),
            (
                indoc! {"
                name: my_cache
                redis: { pool: { max_size: 1, min_idle: 2 } }
            "},
                "2",
                "min_idle must be less than or equal to max_size",
            ),
            (
                indoc! {"
                name: my_cache
                redis:
                  cluster: { urls: [redis://localhost:6379] }
                  connection_timeout: 0ns
                  response_timeout: 1s
            "},
                "0ns",
                "connection_timeout must be greater than zero",
            ),
            (
                indoc! {"
                name: my_cache
                redis:
                  cluster: { urls: [redis://localhost:6379] }
                  response_timeout: 0ms
                  connection_timeout: 1s
            "},
                "0ms",
                "response_timeout must be greater than zero",
            ),
            (
                indoc! {"
                name: my_cache
                redis:
                  cluster: { urls: [redis://localhost:6379] }
                  pool: { max_size: 1, min_idle: 2 }
            "},
                "2",
                "min_idle must be less than or equal to max_size",
            ),
        ] {
            let error = parser
                .parse_yaml(yaml)
                .err()
                .ok_or("invalid Redis configuration was accepted")?;
            let apollo_configuration::ConfigError::ValidationError(errors) = error else {
                return Err("expected a validation error".into());
            };
            assert_eq!(
                errors.code().ok_or("missing root code")?.to_string(),
                "apollo::configuration::schema"
            );
            let mut related = errors.related().ok_or("missing field diagnostic")?;
            let diagnostic = related.next().ok_or("missing field diagnostic")?;
            assert!(related.next().is_none());
            assert_eq!(diagnostic.to_string(), message);
            assert_eq!(
                diagnostic.code().ok_or("missing field code")?.to_string(),
                "apollo::configuration::validation"
            );
            let mut labels = diagnostic.labels().ok_or("missing field label")?;
            let label = labels.next().ok_or("missing field label")?;
            assert!(labels.next().is_none());
            let source = errors
                .source_code()
                .ok_or("missing diagnostic source")?
                .read_span(label.inner(), 0, 0)?;
            let offset = label.offset() - source.span().offset();
            assert_eq!(
                source.data().get(offset..offset + label.len()),
                Some(value.as_bytes())
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn build_rejects_invalid_client_before_checkout() -> Result<(), Box<dyn std::error::Error>>
    {
        let parser = ConfigParser::<RedisCacheConfig>::builder().build()?;
        for (redis, detail) in [
            (
                serde_json::json!({ "connection_timeout": "0s" }),
                "connection_timeout must be greater than zero",
            ),
            (
                serde_json::json!({
                    "cluster": { "urls": ["redis://127.0.0.1:1"] },
                    "pool": { "max_size": 1, "min_idle": 2 }
                }),
                "min_idle must be less than or equal to max_size",
            ),
        ] {
            for required_to_start in [false, true] {
                let mut config = parser.parse_yaml(indoc! {"name: bounds"})?;
                // Deserialization supplies a typed value without parser validation.
                config.redis = serde_json::from_value(redis.clone())?;
                config.required_to_start = required_to_start;
                let error = config
                    .clone()
                    .build()
                    .await
                    .err()
                    .ok_or("invalid client configuration was accepted")?;
                assert_eq!(
                    error.code().ok_or("missing cache error code")?.to_string(),
                    "apollo::cache::redis::config"
                );
                let BuildError::Client { source } = error else {
                    return Err("expected the client configuration error before checkout".into());
                };
                assert_eq!(
                    source.kind(),
                    apollo_redis_client::redis::ErrorKind::InvalidClientConfig
                );
                assert_eq!(source.detail(), Some(detail));

                config.ttl = std::time::Duration::from_millis(500).into();
                assert!(matches!(
                    config.build().await,
                    Err(BuildError::TtlTooShort { ttl_millis: 500 })
                ));
            }
        }
        Ok(())
    }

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
