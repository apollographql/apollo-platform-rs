//! Configuration for connecting to Redis.

use std::num::NonZeroUsize;

use apollo_configuration::{ErrorCollector, configuration, types::Url};
use apollo_redaction::Redacted;
use redis::IntoConnectionInfo;

/// Configuration for connection pooling.
#[configuration]
pub struct PoolConfig {
    /// Maximum number of open connections in the pool.
    #[config(default = NonZeroUsize::new(10).unwrap())]
    pub max_size: NonZeroUsize,
    // ...other things like connection_timeout *could* be provided, but we should be careful to
    // make sure we understand the relation between bb8 timeouts and redis-rs timeouts.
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

    // Note: these can also be specified in connection URLs. Should we support them as separate
    // fields?
    /// Username TODO(@goto-bus-stop): actually use this
    username: Option<String>,
    /// Password TODO(@goto-bus-stop): actually use this
    password: Option<String>,

    /// Database number to connect to. By default, 0 is used. TODO(@goto-bus-stop): actually use this
    database: u8,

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
}
