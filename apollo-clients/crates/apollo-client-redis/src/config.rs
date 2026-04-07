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
    #[config(validate = vec_can_be_connection_info)]
    pub urls: Vec<Redacted<Url>>,

    /// When true (the default), read requests are sent to replicas, and write requests are sent to
    /// the primary node. This is usually good for performance.
    #[config(default = true)]
    pub read_from_replicas: bool,
}

/// Configuration for connecting to Redis.
#[configuration(validate = RedisConfig::validate)]
pub struct RedisConfig {
    /// Redis URL when connecting to a single Redis server.
    ///
    /// When using Redis Cluster, configure `cluster.urls` instead.
    #[config(validate = opt_can_be_connection_info)]
    pub url: Option<Redacted<Url>>,

    /// Configuration for connecting to Redis Cluster.
    pub cluster: ClusterConfig,

    #[config(default = std::time::Duration::from_millis(500).into())]
    pub response_timeout: Duration,

    #[config(default = std::time::Duration::from_secs(1).into())]
    pub connection_timeout: Duration,

    /// Configuration for connection pooling.
    pub pool: PoolConfig,
}

impl RedisConfig {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        if self.url.is_some() && !self.cluster.urls.is_empty() {
            errors.nest("cluster").nest("urls").report_simple(
                "conflicting configuration: only one of `url` and `cluster.urls` can be set",
            );
        }
        if self.url.is_none() && self.cluster.urls.is_empty() {
            errors.report_simple("must provide a value for `url` or `cluster.urls`");
        }
    }

    /// Returns true if the configuration contains cluster URLs.
    pub(crate) fn is_cluster(&self) -> bool {
        !self.cluster.urls.is_empty()
    }

    /// Returns a value for the `db.connection.pool.name` attribute according to OTel semantic
    /// convention recommendation.
    ///
    /// Reference: <https://opentelemetry.io/docs/specs/semconv/registry/attributes/db/#db-client-connection-pool-name>
    pub(crate) fn default_pool_name(&self) -> String {
        if let Some(info) = self
            .url
            .as_ref()
            .and_then(|url| (**url.unredact()).clone().into_connection_info().ok())
        {
            format!("{}/{}", info.addr(), info.redis_settings().db())
        } else if let Some(info) = self
            .cluster
            .urls
            .first()
            .and_then(|url| (**url.unredact()).clone().into_connection_info().ok())
        {
            format!("{}/{}", info.addr(), info.redis_settings().db())
        } else {
            "redis".to_string()
        }
    }
}

fn can_be_connection_info(url: &Url, mut errors: ErrorCollector<'_>) {
    if let Err(err) = (**url).clone().into_connection_info() {
        errors.report_simple(err);
    }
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
    use apollo_configuration::parse_yaml;
    use apollo_configuration::export_json_schema;
    use insta::assert_json_snapshot;
    use super::*;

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
