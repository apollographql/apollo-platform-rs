use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::{Duration, Url};

/// Configuration for the Redis client.
#[configuration(validate = validate_redis_config)]
pub struct RedisConfig {
    /// Connection mode: single-node or cluster.
    #[config(required)]
    pub connection: ConnectionMode,

    /// Maximum time to wait when establishing a new connection.
    pub connection_timeout: Option<Duration>,

    /// Maximum time to wait for a response to a command.
    pub response_timeout: Option<Duration>,

    /// Username for Redis AUTH. Overrides any username embedded in the connection URL.
    pub username: Option<String>,

    /// Password for Redis AUTH. Overrides any password embedded in the connection URL.
    ///
    /// Use `${env.REDIS_PASSWORD}` to avoid storing secrets in config files.
    pub password: Option<String>,

    /// TLS configuration. When set, TLS is enabled for the connection.
    pub tls: Option<TlsConfig>,
}

fn validate_redis_config(config: &RedisConfig, mut errors: ErrorCollector<'_>) {
    if let Some(tls) = &config.tls {
        match (&tls.client_cert, &tls.client_key) {
            (Some(_), None) => errors
                .nest("tls")
                .report_simple("`client_key` is required when `client_cert` is set"),
            (None, Some(_)) => errors
                .nest("tls")
                .report_simple("`client_cert` is required when `client_key` is set"),
            _ => {}
        }
    }
}

/// Redis connection mode.
#[configuration]
pub enum ConnectionMode {
    /// Connect to a single Redis server.
    Single {
        /// Redis connection URL (e.g., `redis://localhost:6379/0` or `rediss://...` for TLS).
        #[config(required)]
        url: Url,
    },

    /// Connect to a Redis Cluster.
    Cluster {
        /// Seed node URLs for cluster topology discovery.
        ///
        /// At least one URL is required. All nodes must use the same TLS mode and credentials.
        #[config(required, validate = nodes_non_empty)]
        nodes: Vec<Url>,

        /// Route read commands to replica nodes. Defaults to `false` (all commands go to primaries).
        #[config(default = false)]
        read_from_replicas: bool,
    },
}

fn nodes_non_empty(nodes: &[Url], mut errors: ErrorCollector<'_>) {
    if nodes.is_empty() {
        errors.report_simple("at least one cluster node must be specified");
    }
}

/// TLS configuration for Redis connections.
///
/// PEM content can be provided inline or via env var expansion (e.g., `${env.REDIS_TLS_CERT}`).
#[configuration]
pub struct TlsConfig {
    /// PEM-encoded client certificate for mutual TLS (mTLS). Must be paired with `client_key`.
    pub client_cert: Option<String>,

    /// PEM-encoded client private key for mutual TLS (mTLS). Must be paired with `client_cert`.
    pub client_key: Option<String>,

    /// PEM-encoded CA certificate used to verify the server. When absent, system roots are used.
    pub ca_cert: Option<String>,

    /// Skip server certificate verification. Insecure — for development and testing only.
    ///
    /// Note: only takes effect for cluster connections; single-node TLS always verifies the server.
    #[config(default = false)]
    pub insecure: bool,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ParseYamlOptions;

    use super::*;

    fn parse(yaml: &str) -> RedisConfig {
        apollo_configuration::parse_yaml(yaml, &ParseYamlOptions::default())
            .expect("valid config")
    }

    #[test]
    fn single_node_minimal() {
        let config = parse("connection:\n  single:\n    url: redis://localhost:6379/0");
        let ConnectionMode::Single { url } = &config.connection else {
            panic!("expected Single");
        };
        assert_eq!(url.host_str(), Some("localhost"));
        assert_eq!(url.port(), Some(6379));
        assert_eq!(url.path(), "/0");
    }

    #[test]
    fn single_node_with_auth_and_timeouts() {
        let config = parse(
            r#"
            connection:
              single:
                url: redis://localhost:6379
            username: alice
            password: secret
            connection_timeout: 5s
            response_timeout: 30s
            "#,
        );
        assert_eq!(config.username.as_deref(), Some("alice"));
        assert_eq!(config.password.as_deref(), Some("secret"));
        assert!(config.connection_timeout.is_some());
        assert!(config.response_timeout.is_some());
    }

    #[test]
    fn cluster_node() {
        let config = parse(
            r#"
            connection:
              cluster:
                nodes:
                  - redis://node1:6379
                  - redis://node2:6379
                read_from_replicas: true
            "#,
        );
        let ConnectionMode::Cluster {
            nodes,
            read_from_replicas,
        } = &config.connection
        else {
            panic!("expected Cluster");
        };
        assert_eq!(nodes.len(), 2);
        assert!(*read_from_replicas);
    }

    #[test]
    fn tls_cert_without_key_is_invalid() {
        let result = apollo_configuration::parse_yaml::<RedisConfig>(
            r#"
            connection:
              single:
                url: rediss://localhost:6380
            tls:
              client_cert: "--- cert ---"
            "#,
            &ParseYamlOptions::default(),
        );
        assert!(result.is_err());
    }
}
