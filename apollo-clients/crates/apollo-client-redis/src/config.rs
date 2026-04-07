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

/// Configuration for connecting to Redis Cluster.
#[configuration]
pub struct ClusterConfig {
    /// URLs of the servers in the cluster.
    #[config(range(min = 1), validate = vec_can_be_connection_info)]
    pub urls: Vec<Redacted<Url>>,

    /// When true (the default), read requests are sent to replicas, and write requests are sent to
    /// the primary node. This is usually good for performance.
    #[config(default = true)]
    pub read_from_replicas: bool,
}

/// Configuration for connecting to a single Redis server.
#[configuration]
pub struct ServerConfig {
    /// Redis URL when connecting to a single Redis server.
    ///
    /// When using Redis Cluster, configure `cluster.urls` instead.
    #[config(
        validate = redacted_can_be_connection_info,
        default = "redis://127.0.0.1:6397/0".parse().unwrap(),
    )]
    pub url: Redacted<Url>,
}

/// Configuration for connecting to Redis.
#[configuration]
#[serde(untagged)]
pub enum RedisConnectionConfig {
    /// Configuration for connecting to a single Redis server.
    #[config(default)]
    Single(ServerConfig),
    /// Configuration for connecting to Redis Cluster.
    Cluster(ClusterConfig),
}

/// Configuration for connecting to Redis.
#[configuration(validate = RedisConfig::validate)]
pub struct RedisConfig {
    /// Connection configuration. The default is to connect to a single Redis server on localhost.
    #[serde(flatten)]
    pub connection: RedisConnectionConfig,

    /// Timeout waiting for responses to Redis commands.
    #[config(default = "500ms".parse().unwrap())]
    pub response_timeout: Duration,

    /// Timeout for establishing connections to Redis.
    #[config(default = "1s".parse().unwrap())]
    pub connection_timeout: Duration,

    /// Configuration for connection pooling.
    pub pool: PoolConfig,
}

impl RedisConfig {
    /// Returns a value for the `db.connection.pool.name` attribute according to OTel semantic
    /// convention recommendation.
    ///
    /// Reference: <https://opentelemetry.io/docs/specs/semconv/registry/attributes/db/#db-client-connection-pool-name>
    pub(crate) fn default_pool_name(&self) -> String {
        match &self.connection {
            RedisConnectionConfig::Single(single) => {
                if let Ok(info) = (**single.url.unredact()).clone().into_connection_info() {
                    return format!("{}/{}", info.addr(), info.redis_settings().db());
                }
            }
            RedisConnectionConfig::Cluster(cluster) => {
                if let Some(info) = cluster
                    .urls
                    .first()
                    .and_then(|url| (**url.unredact()).clone().into_connection_info().ok())
                {
                    return format!("{}/{}", info.addr(), info.redis_settings().db());
                }
            }
        }
        "redis".to_string()
    }
}

fn can_be_connection_info(url: &Url, mut errors: ErrorCollector<'_>) {
    if let Err(err) = (**url).clone().into_connection_info() {
        errors.report_simple(err);
    }
}

fn redacted_can_be_connection_info(url: &Redacted<Url>, errors: ErrorCollector<'_>) {
    can_be_connection_info(url.unredact(), errors);
}

fn opt_can_be_connection_info(url: &Option<Redacted<Url>>, errors: ErrorCollector<'_>) {
    if let Some(url) = url {
        can_be_connection_info(url.unredact(), errors);
    }
}

fn vec_can_be_connection_info(urls: &[Redacted<Url>], mut errors: ErrorCollector<'_>) {
    for (index, url) in urls.iter().enumerate() {
        can_be_connection_info(url.unredact(), errors.nest(index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::export_json_schema;
    use apollo_configuration::parse_yaml;
    use insta::assert_json_snapshot;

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
            "cluster: { urls: [redis://10.1.2.1, redis://10.1.2.2, redis://10.1.2.3] }",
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
