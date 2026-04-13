//! Configuration for connecting to Redis.

use std::num::NonZeroU32;

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;
use apollo_configuration::types::Url;
use apollo_redaction::Redacted;
use redis::IntoConnectionInfo;

/// Configuration for connection pooling.
#[configuration]
pub struct PoolConfig {
    /// Maximum number of open connections in the pool.
    #[config(default = NonZeroU32::new(10).unwrap())]
    pub max_size: NonZeroU32,

    /// Minimum idle open connections maintained in the pool.
    pub min_idle: Option<u32>,
}

/// Strategy for routing read commands in a Redis Cluster.
#[configuration]
pub enum ReadRoutingStrategy {
    /// Route all reads to the primary node.
    Primary,
    /// Route reads to a random replica. Falls back to the primary if no replica is available.
    #[config(default)]
    RandomReplica,
    /// Route reads to replicas in round-robin order. Falls back to the primary if no replica is
    /// available.
    RoundRobin,
}

/// Shared connection settings for both single-server and cluster Redis configurations.
#[configuration]
pub(crate) struct RedisConnectionSettings {
    /// Timeout waiting for responses to Redis commands.
    #[config(default = "500ms".parse().unwrap())]
    pub(crate) response_timeout: Duration,

    /// Timeout for establishing connections to Redis.
    #[config(default = "1s".parse().unwrap())]
    pub(crate) connection_timeout: Duration,

    /// Configuration for connection pooling.
    pub(crate) pool: PoolConfig,
}

/// Configuration for a single Redis server connection.
#[configuration]
pub struct SingleRedisConfig {
    /// Redis connection URL.
    #[config(
        validate = can_be_connection_info,
        default = "redis://127.0.0.1:6397/0".parse().unwrap(),
    )]
    pub(crate) url: Redacted<Url>,

    #[serde(flatten)]
    pub(crate) connection: RedisConnectionSettings,
}

/// Configuration for a Redis Cluster connection.
#[configuration]
pub struct ClusterRedisConfig {
    /// URLs of the servers in the cluster.
    #[config(range(min = 1), validate = vec_can_be_connection_info)]
    pub(crate) urls: Vec<Redacted<Url>>,

    /// Strategy for routing read commands. Replica strategies improve read performance by
    /// distributing load across replica nodes.
    pub(crate) read_routing_strategy: ReadRoutingStrategy,

    #[serde(flatten)]
    pub(crate) connection: RedisConnectionSettings,
}

/// Configuration for connecting to Redis.
///
/// Can be constructed programmatically via [`RedisConfig::single_builder`] or
/// [`RedisConfig::cluster_builder`], or parsed from YAML.
///
/// # YAML — single server
///
/// ```yaml
/// url: redis://127.0.0.1:6379/0
/// response_timeout: 500ms
/// connection_timeout: 1s
/// pool:
///   max_size: 10
/// ```
///
/// # YAML — cluster
///
/// ```yaml
/// urls: [redis://node1:6379, redis://node2:6379]
/// read_routing_strategy: random_replica
/// response_timeout: 500ms
/// connection_timeout: 1s
/// pool:
///   max_size: 10
/// ```
#[configuration]
#[serde(untagged)]
#[non_exhaustive]
pub enum RedisConfig {
    /// Connect to a single Redis server.
    #[config(default)]
    Single(SingleRedisConfig),
    /// Connect to a Redis Cluster.
    Cluster(ClusterRedisConfig),
}

impl RedisConfig {
    /// Returns a builder for single-server Redis configuration.
    pub fn single_builder() -> SingleRedisConfigBuilder {
        SingleRedisConfigBuilder::new()
    }

    /// Returns a builder for Redis Cluster configuration.
    ///
    /// `urls` must contain at least one cluster node URL.
    pub fn cluster_builder(urls: Vec<Url>) -> ClusterRedisConfigBuilder {
        ClusterRedisConfigBuilder::new(urls)
    }

    /// Returns a value for the `db.connection.pool.name` attribute according to OTel semantic
    /// convention recommendation.
    ///
    /// Reference: <https://opentelemetry.io/docs/specs/semconv/registry/attributes/db/#db-client-connection-pool-name>
    pub(crate) fn default_pool_name(&self) -> String {
        let url = match self {
            RedisConfig::Single(single) => (**single.url.unredact()).clone(),
            RedisConfig::Cluster(cluster) => match cluster.urls.first() {
                Some(url) => (**url.unredact()).clone(),
                None => return "redis".to_string(),
            },
        };
        if let Ok(info) = url.into_connection_info() {
            return format!("{}/{}", info.addr(), info.redis_settings().db());
        }
        "redis".to_string()
    }
}

/// Builder for single-server Redis configuration.
///
/// Obtain one with [`RedisConfig::single_builder`].
pub struct SingleRedisConfigBuilder {
    url: Url,
    response_timeout: Duration,
    connection_timeout: Duration,
    pool: PoolConfig,
}

impl SingleRedisConfigBuilder {
    fn new() -> Self {
        Self {
            url: "redis://127.0.0.1:6397/0".parse().unwrap(),
            response_timeout: "500ms".parse().unwrap(),
            connection_timeout: "1s".parse().unwrap(),
            pool: PoolConfig::default(),
        }
    }

    /// Sets the Redis server URL.
    pub fn url(mut self, url: Url) -> Self {
        self.url = url;
        self
    }

    /// Sets the response timeout.
    pub fn response_timeout(mut self, timeout: Duration) -> Self {
        self.response_timeout = timeout;
        self
    }

    /// Sets the connection timeout.
    pub fn connection_timeout(mut self, timeout: Duration) -> Self {
        self.connection_timeout = timeout;
        self
    }

    /// Sets the connection pool configuration.
    pub fn pool(mut self, pool: PoolConfig) -> Self {
        self.pool = pool;
        self
    }

    /// Builds the [`RedisConfig`].
    pub fn build(self) -> RedisConfig {
        RedisConfig::Single(SingleRedisConfig {
            url: Redacted::new(self.url),
            connection: RedisConnectionSettings {
                response_timeout: self.response_timeout,
                connection_timeout: self.connection_timeout,
                pool: self.pool,
            },
        })
    }
}

/// Builder for Redis Cluster configuration.
///
/// Obtain one with [`RedisConfig::cluster_builder`].
pub struct ClusterRedisConfigBuilder {
    urls: Vec<Url>,
    read_routing_strategy: ReadRoutingStrategy,
    response_timeout: Duration,
    connection_timeout: Duration,
    pool: PoolConfig,
}

impl ClusterRedisConfigBuilder {
    fn new(urls: Vec<Url>) -> Self {
        Self {
            urls,
            read_routing_strategy: ReadRoutingStrategy::default(),
            response_timeout: "500ms".parse().unwrap(),
            connection_timeout: "1s".parse().unwrap(),
            pool: PoolConfig::default(),
        }
    }

    /// Sets the read routing strategy.
    pub fn read_routing_strategy(mut self, strategy: ReadRoutingStrategy) -> Self {
        self.read_routing_strategy = strategy;
        self
    }

    /// Sets the response timeout.
    pub fn response_timeout(mut self, timeout: Duration) -> Self {
        self.response_timeout = timeout;
        self
    }

    /// Sets the connection timeout.
    pub fn connection_timeout(mut self, timeout: Duration) -> Self {
        self.connection_timeout = timeout;
        self
    }

    /// Sets the connection pool configuration.
    pub fn pool(mut self, pool: PoolConfig) -> Self {
        self.pool = pool;
        self
    }

    /// Builds the [`RedisConfig`].
    pub fn build(self) -> RedisConfig {
        RedisConfig::Cluster(ClusterRedisConfig {
            urls: self.urls.into_iter().map(Redacted::new).collect(),
            read_routing_strategy: self.read_routing_strategy,
            connection: RedisConnectionSettings {
                response_timeout: self.response_timeout,
                connection_timeout: self.connection_timeout,
                pool: self.pool,
            },
        })
    }
}

fn can_be_connection_info(url: &Redacted<Url>, mut errors: ErrorCollector<'_>) {
    if let Err(err) = (**url.unredact()).clone().into_connection_info() {
        errors.report_simple(err);
    }
}

fn vec_can_be_connection_info(urls: &[Redacted<Url>], mut errors: ErrorCollector<'_>) {
    for (index, url) in urls.iter().enumerate() {
        can_be_connection_info(url, errors.nest(index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::export_json_schema;
    use apollo_configuration::parse_yaml;
    use insta::assert_json_snapshot;

    #[test]
    fn parse_single_server_config() {
        parse_yaml::<RedisConfig>(
            r#"
            pool:
                min_idle: 2
                max_size: 5
            url: redis://localhost:6379
            response_timeout: 50ms
            connection_timeout: 5s
        "#,
            &Default::default(),
        )
        .expect("should parse");
    }

    #[test]
    fn parse_cluster_server_config() {
        parse_yaml::<RedisConfig>(
            r#"
            pool:
                min_idle: 2
                max_size: 5
            urls: [redis://127.0.0.1:6379, redis://127.0.0.2:6379, redis://127.0.0.3:6379, redis://127.0.0.4:6379]
            response_timeout: 50ms
            connection_timeout: 5s
        "#,
            &Default::default(),
        )
        .expect("should parse");
    }

    #[test]
    fn default_pool_name() {
        // w/ explicit database ID
        let config: RedisConfig =
            parse_yaml("url: redis://10.1.2.8/0", &Default::default()).expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.8:6379/0");

        // w/ explicit port
        let config: RedisConfig =
            parse_yaml("url: redis://10.1.2.8:6378", &Default::default()).expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.8:6378/0");

        // use first cluster node
        let config: RedisConfig = parse_yaml(
            "urls: [redis://10.1.2.1, redis://10.1.2.2, redis://10.1.2.3]",
            &Default::default(),
        )
        .expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.1:6379/0");
    }

    #[test]
    fn json_schema() {
        let schema = export_json_schema::<RedisConfig>();
        assert_json_snapshot!(schema);
    }
}
