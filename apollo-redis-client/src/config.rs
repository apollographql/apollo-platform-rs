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

/// Shared configuration for both single-server and cluster Redis configurations.
#[configuration]
pub(crate) struct BaseRedisConfig {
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
    pub(crate) base: BaseRedisConfig,
}

/// Cluster node configuration for a Redis Cluster connection.
#[configuration]
pub struct ClusterConnectionConfig {
    /// URLs of the servers in the cluster.
    #[config(range(min = 1), validate = vec_can_be_connection_info)]
    pub(crate) urls: Vec<Redacted<Url>>,

    /// Strategy for routing read commands. Replica strategies improve read performance by
    /// distributing load across replica nodes.
    pub(crate) read_routing_strategy: ReadRoutingStrategy,
}

/// Configuration for a Redis Cluster connection.
#[configuration]
pub struct ClusterRedisConfig {
    /// Cluster node configuration.
    pub(crate) cluster: ClusterConnectionConfig,

    #[serde(flatten)]
    pub(crate) base: BaseRedisConfig,
}

/// Configuration for connecting to Redis.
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
    /// Returns a value for the `db.connection.pool.name` attribute according to OTel semantic
    /// convention recommendation.
    ///
    /// Reference: <https://opentelemetry.io/docs/specs/semconv/registry/attributes/db/#db-client-connection-pool-name>
    pub(crate) fn default_pool_name(&self) -> String {
        let url = match self {
            RedisConfig::Single(single) => (**single.url.unredact()).clone(),
            RedisConfig::Cluster(cluster) => match cluster.cluster.urls.first() {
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
    use apollo_configuration::ConfigParser;
    use apollo_configuration::export_json_schema;
    use indoc::indoc;
    use insta::assert_json_snapshot;

    #[test]
    fn parse_single_server_config() {
        ConfigParser::<RedisConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                pool:
                    min_idle: 2
                    max_size: 5
                url: redis://localhost:6379
                response_timeout: 50ms
                connection_timeout: 5s
            "#})
            .expect("should parse");
    }

    #[test]
    fn parse_cluster_server_config() {
        ConfigParser::<RedisConfig>::builder().build().unwrap().parse_yaml(indoc! {r#"
            cluster:
                urls: [redis://127.0.0.1:6379, redis://127.0.0.2:6379, redis://127.0.0.3:6379, redis://127.0.0.4:6379]
            pool:
                min_idle: 2
                max_size: 5
            response_timeout: 50ms
            connection_timeout: 5s
            "#})
        .expect("should parse");
    }

    #[test]
    fn default_pool_name() {
        // w/ explicit database ID
        let config: RedisConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                url: redis://10.1.2.8/0
            "#})
            .expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.8:6379/0");

        // w/ explicit port
        let config: RedisConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                url: redis://10.1.2.8:6378
            "#})
            .expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.8:6378/0");

        // use first cluster node
        let config: RedisConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                cluster:
                    urls: [redis://10.1.2.1, redis://10.1.2.2, redis://10.1.2.3]
            "#})
            .expect("valid");
        assert_eq!(config.default_pool_name(), "10.1.2.1:6379/0");
    }

    #[test]
    fn json_schema() {
        let schema = export_json_schema::<RedisConfig>();
        assert_json_snapshot!(schema);
    }
}
