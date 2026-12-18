//! Observability-enabled Redis/Valkey client utilities for Apollo platform.
//!
//! Provides a connection pool in [`RedisClient`] that abstracts over regular and cluster
//! deployments, and emits telemetry according to OTel semantic conventions.
//!
//! # Getting Started
//!
//! Create a client from configuration using [`RedisClient::new`]. Then obtain a connection with
//! [`RedisClient::get`]. You can interact with this connection using the command APIs from
//! the [`redis`] crate, accessible through `apollo_redis_client::redis`.
//!
//! ```no_run
//! use apollo_redis_client::RedisClient;
//! use apollo_redis_client::config::RedisConfig;
//! use apollo_redis_client::redis;
//! use apollo_redis_client::redis::AsyncTypedCommands as _;
//!
//! # #[tokio::main]
//! # async fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let config = RedisConfig::default();
//! let client = RedisClient::new(config).expect("config is valid");
//!
//! // Obtain a connection
//! let mut conn = client.get().await?;
//!
//! conn.rpush("list", "a").await?;
//! conn.rpush("list", "b").await?;
//! let value = conn.lrange("list", 0, -1).await?;
//! assert_eq!(value[0], "a");
//! # Ok(()) }
//! ```
//!
//! # Telemetry
//!
//! The metrics and spans in this crate are based on the [OTel semantic conventions for
//! databases][semconv].
//!
//! This crate provides pool metrics:
//!
//! - [`db.client.connection.idle.min`][] - The minimum number of idle open connections allowed
//! - [`db.client.connection.idle.max`][] and [`db.client.connection.max`][] - The maximum number of
//!   open connections allowed (in this crate, these values are always the same).
//! - [`db.client.connection.count`][] - Current open connections by state (idle/used)
//! - [`db.client.connection.pending_requests`][] - Current pending requests for an open connection
//! - [`db.client.connection.timeouts`][] - The number of connection timeouts that have occurred trying
//!   to obtain a connection from the pool
//! - [`db.client.connection.create_time`][] - The time it took to establish new connections
//! - [`db.client.connection.wait_time`][] - The time it took to borrow a connection from the pool
//! - [`db.client.connection.use_time`][] - The time between borrowing a connection and returning it
//!   to the pool
//!
//! And an operation metric:
//! - [`db.client.operation.duration`][] - Command duration from the application's point of view (eg.
//!   including retries).
//!
//! And an [operation span][], which is named for the Redis command being executed.
//!
//! [semconv]: https://opentelemetry.io/docs/specs/semconv/db/redis/
//! [operation span]: https://opentelemetry.io/docs/specs/semconv/db/redis/#spans
//! [`db.client.operation.duration`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientoperationduration
//! [`db.client.connection.idle.min`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionidlemin
//! [`db.client.connection.idle.max`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionidlemax
//! [`db.client.connection.max`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionmax
//! [`db.client.connection.count`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectioncount
//! [`db.client.connection.pending_requests`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionpending_requests
//! [`db.client.connection.timeouts`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectiontimeouts
//! [`db.client.connection.create_time`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectioncreate_time
//! [`db.client.connection.wait_time`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionwait_time
//! [`db.client.connection.use_time`]: https://opentelemetry.io/docs/specs/semconv/db/database-metrics/#metric-dbclientconnectionuse_time
//!
//! ## Limitations
//!
//! Some attributes from the OTel semantic conventions are not available, or only available in
//! some situations.
//!
//! - `server.address` and `server.port` are not available for Redis Cluster connections.
//! - `network.peer.*` are not available.
//! - `db.stored_procedure.name` is not populated when executing Lua functions or scripts.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::sync::Arc;

use crate::config::PoolConfig;
use crate::config::RedisConfig;
use crate::metrics::Metrics;
use crate::pool::WithConnectionCreateTelemetry;
use crate::pool::WithConnectionOperationTelemetry;
use crate::pool::WithPoolTelemetry;

pub mod config;
mod connection;
mod metrics;
mod pool;

use miette::Diagnostic as _;
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute;

/// Expose the underlying redis client library.
pub use redis;
use redis::AsyncConnectionConfig;

/// Error type for the connection pool.
pub type PoolError = bb8::RunError<redis::RedisError>;

const SYSTEM_NAME: &str = "redis";
const DEFAULT_PORT: u16 = 6379;

fn base_attributes(pool_name: &str, client: &RedisClientKind) -> Arc<[KeyValue]> {
    let mut attrs = vec![
        KeyValue::new(attribute::DB_SYSTEM_NAME, SYSTEM_NAME),
        KeyValue::new(
            attribute::DB_CLIENT_CONNECTION_POOL_NAME,
            Arc::from(pool_name),
        ),
    ];
    if let RedisClientKind::Single { client, .. } = client {
        match client.get_connection_info().addr() {
            redis::ConnectionAddr::Tcp(host, port)
            | redis::ConnectionAddr::TcpTls { host, port, .. } => {
                attrs.push(KeyValue::new(
                    attribute::SERVER_ADDRESS,
                    Arc::from(host.clone()),
                ));
                if *port != DEFAULT_PORT {
                    attrs.push(KeyValue::new(attribute::SERVER_PORT, i64::from(*port)));
                }
            }
            redis::ConnectionAddr::Unix(path) => {
                attrs.push(KeyValue::new(
                    attribute::SERVER_ADDRESS,
                    Arc::from(path.to_string_lossy()),
                ));
            }
            // non-exhaustive
            _ => {}
        }
    }
    Arc::from(attrs)
}

fn configure_pool<M>(config: PoolConfig) -> bb8::Builder<M>
where
    M: bb8::ManageConnection,
{
    let PoolConfig { max_size, min_idle } = config;

    bb8::Pool::builder()
        .max_size(max_size.get())
        .min_idle(min_idle)
}

/// Any kind of Redis connection: either to a single server or to a cluster.
#[doc(hidden)]
pub enum RedisConnection {
    /// A connection to a single Redis server.
    Single(redis::aio::MultiplexedConnection),
    /// A connection to a Redis Cluster.
    Cluster(redis::cluster_async::ClusterConnection<redis::aio::MultiplexedConnection>),
}

impl redis::aio::ConnectionLike for RedisConnection {
    fn get_db(&self) -> i64 {
        match self {
            RedisConnection::Single(conn) => conn.get_db(),
            RedisConnection::Cluster(conn) => conn.get_db(),
        }
    }

    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        match self {
            RedisConnection::Single(conn) => conn.req_packed_command(cmd),
            RedisConnection::Cluster(conn) => conn.req_packed_command(cmd),
        }
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        match self {
            RedisConnection::Single(conn) => conn.req_packed_commands(pipeline, offset, count),
            RedisConnection::Cluster(conn) => conn.req_packed_commands(pipeline, offset, count),
        }
    }
}

/// The underlying [`redis`] client for a pool.
#[derive(Clone)]
#[doc(hidden)]
pub enum RedisClientKind {
    /// A single-server redis client.
    Single {
        client: redis::Client,
        connection_config: AsyncConnectionConfig,
    },
    /// A redis cluster client.
    Cluster(redis::cluster::ClusterClient),
}

impl bb8::ManageConnection for RedisClientKind {
    type Error = <redis::Client as bb8::ManageConnection>::Error;
    type Connection = RedisConnection;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        match self {
            RedisClientKind::Single {
                client,
                connection_config,
            } => client
                .get_multiplexed_async_connection_with_config(connection_config)
                .await
                .map(RedisConnection::Single),
            RedisClientKind::Cluster(client) => {
                client.connect().await.map(RedisConnection::Cluster)
            }
        }
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        match (self, conn) {
            (RedisClientKind::Single { client, .. }, RedisConnection::Single(conn)) => {
                client.is_valid(conn).await
            }
            (RedisClientKind::Cluster(client), RedisConnection::Cluster(conn)) => {
                client.is_valid(conn).await
            }
            _ => unreachable!(
                "tried to mismatch cluster/single client and cluster/single connection?"
            ),
        }
    }

    fn has_broken(&self, conn: &mut Self::Connection) -> bool {
        match (self, conn) {
            (RedisClientKind::Single { client, .. }, RedisConnection::Single(conn)) => {
                client.has_broken(conn)
            }
            (RedisClientKind::Cluster(client), RedisConnection::Cluster(conn)) => {
                client.has_broken(conn)
            }
            _ => unreachable!(
                "tried to mismatch cluster/single client and cluster/single connection?"
            ),
        }
    }
}

/// A bb8 manager implementation that:
/// - Abstracts over single-server and clustered Redis connections
/// - Records a `create_time` metric when establishing connections
type InstrumentedRedisClient =
    WithConnectionCreateTelemetry<WithConnectionOperationTelemetry<RedisClientKind>>;

/// A telemetry-enabled smart pointer wrapping a connection.
pub type PooledConnection<'a> = pool::PooledConnection<'a, InstrumentedRedisClient>;

/// A telemetry-enabled Redis client pool for any kind of Redis connection, including Cluster deployments.
///
/// Create a client from configuration using [`RedisClient::new`]. Then obtain a connection with
/// [`RedisClient::get`]. You can interact with this connection using the command APIs from
/// the [`redis`] crate, accessible through `apollo_redis_client::redis`.
///
/// # Example
///
/// ```no_run
/// use apollo_redis_client::RedisClient;
/// use apollo_redis_client::config::RedisConfig;
/// use apollo_redis_client::redis;
/// use apollo_redis_client::redis::AsyncTypedCommands as _;
///
/// #[tokio::main]
/// async fn main() -> Result<(), Box<dyn std::error::Error>> {
///     let config = RedisConfig::default();
///     let client = RedisClient::new(config).expect("config is valid");
///
///     let mut conn = client.get().await?;
///
///     // Use commands directly on the connection:
///     let value = conn.get("key").await?;
///
///     // Or build commands or pipelines first and then execute them:
///     redis::pipe()
///         .set("a", 1)
///         .set("b", 2)
///         .set("c", 3)
///         .exec_async(&mut conn)
///         .await?;
///
///     // Returns the connection to the pool
///     drop(conn);
///
///     Ok(())
/// }
/// ```
#[derive(Clone)]
pub struct RedisClient {
    pool: WithPoolTelemetry<InstrumentedRedisClient>,
}

impl RedisClient {
    /// Create a Redis client pool from user configuration.
    ///
    /// # Verify connection
    ///
    /// Constructing a client does *not* wait for connections to be established. If you want to
    /// check that you can connect to Redis before starting your application, use `get()` to
    /// obtain a connection:
    ///
    /// ```no_run
    /// # #[tokio::main]
    /// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let config = apollo_redis_client::config::RedisConfig::default();
    /// use apollo_redis_client::RedisClient;
    ///
    /// let client = RedisClient::new(config)?;
    /// // Check that we can connect.
    /// _ = client.get().await?;
    /// #
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns [`redis::ErrorKind::InvalidClientConfig`] when the configuration fails
    /// validation, for example a zero timeout or `pool.min_idle` above `pool.max_size`.
    /// [`redis::RedisError::detail`] names each failed check.
    ///
    /// A configuration parsed through apollo-configuration has already passed these checks.
    /// A cluster configuration can still fail here with the same error kind. Examples are an
    /// empty `urls` list and nodes that use different passwords.
    pub fn new(config: RedisConfig) -> redis::RedisResult<Self> {
        let config = apollo_configuration::validate(config).map_err(|errors| {
            let detail = errors
                .related()
                .into_iter()
                .flatten()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            redis::RedisError::from((
                redis::ErrorKind::InvalidClientConfig,
                "invalid Redis client configuration",
                detail,
            ))
        })?;
        let pool_name = config.default_pool_name();
        let (client, base_config) = match config {
            config::RedisConfig::Single(single) => {
                let client = redis::Client::open((**single.url.unredact()).clone())?;
                let connection_config = AsyncConnectionConfig::new()
                    .set_response_timeout(Some(*single.base.response_timeout))
                    .set_connection_timeout(Some(*single.base.connection_timeout));
                (
                    RedisClientKind::Single {
                        client,
                        connection_config,
                    },
                    single.base,
                )
            }
            config::RedisConfig::Cluster(cluster) => {
                let builder = redis::cluster::ClusterClient::builder(
                    cluster
                        .cluster
                        .urls
                        .iter()
                        .map(|url| (**url.unredact()).clone()),
                );
                let builder = match cluster.cluster.read_routing_strategy {
                    config::ReadRoutingStrategy::Primary => builder,
                    config::ReadRoutingStrategy::RandomReplica => builder
                        .read_routing_strategy(redis::cluster_read_routing::RandomReplicaStrategy),
                    config::ReadRoutingStrategy::RoundRobin => builder.read_routing_strategy(
                        redis::cluster_read_routing::RoundRobinReplicaStrategy::default(),
                    ),
                };
                let client = builder
                    .response_timeout(*cluster.base.response_timeout)
                    .connection_timeout(*cluster.base.connection_timeout)
                    .build()?;
                (RedisClientKind::Cluster(client), cluster.base)
            }
        };

        // We need to add instrumentation on several levels, which is achieved by using various
        // wrapper types:
        // - `WithConnectionCreateTelemetry` instruments the redis-rs client, which is responsible
        // for establishing connections. It records the `create_time` metric.
        // - `WithConnectionOperationTelemetry` wraps connections established by a redis-rs client,
        // emitting spans and metrics when redis commands are issued.
        // - `WithPoolTelemetry` instruments a bb8 pool with connection metrics, and wraps pooled
        // connections in `WithBorrowedConnectionTelemetry`.
        // - `WithBorrowedConnectionTelemetry` instruments a connection returned from the pool,
        // emitting the `use_time` metric. This is different from `WithConnectionOperationTelemetry`,
        // which wraps connections _inside_ the pool; `WithBorrowedConnectionTelemetry` only wraps
        // connections _borrowed from_ the pool.

        let metrics = Arc::new(Metrics::new(base_attributes(&pool_name, &client)));

        let client = WithConnectionOperationTelemetry::new(client, metrics.clone());
        let client = WithConnectionCreateTelemetry::new(client, metrics.clone());

        let pool = WithPoolTelemetry::new(
            configure_pool(base_config.pool)
                .connection_timeout(*base_config.connection_timeout)
                .build_unchecked(client),
            metrics,
        );

        Ok(Self { pool })
    }

    /// Obtain a connection from the pool.
    pub async fn get(&self) -> Result<PooledConnection<'_>, PoolError> {
        self.pool.get().await
    }

    /// Obtain an owned connection from the pool.
    ///
    /// Using an owning `PooledConnection` makes it easier to leak the connection pool. Therefore,
    /// [`RedisClient::get`] (which stores a lifetime-bound reference to the pool) should be
    /// preferred when possible.
    pub async fn get_owned(&self) -> Result<PooledConnection<'static>, PoolError> {
        self.pool.get_owned().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::ConfigParser;
    use apollo_configuration::types::Url;
    use apollo_redaction::Redacted;
    use config::BaseRedisConfig;
    use config::ClusterConnectionConfig;
    use config::ClusterRedisConfig;
    use config::SingleRedisConfig;
    use indoc::indoc;

    #[test]
    fn rejects_invalid_configuration() -> Result<(), Box<dyn std::error::Error>> {
        let address = "127.0.0.1:6379";
        let url: Redacted<Url> =
            format!("redis://bounds-user:bounds-password@{address}").parse()?;
        let topologies = |url: &Redacted<Url>, base: &BaseRedisConfig| {
            [
                RedisConfig::Single(SingleRedisConfig {
                    url: url.clone(),
                    base: base.clone(),
                }),
                RedisConfig::Cluster(ClusterRedisConfig {
                    cluster: ClusterConnectionConfig {
                        urls: vec![url.clone()],
                        ..Default::default()
                    },
                    base: base.clone(),
                }),
            ]
        };
        // Checks what every rejection has in common, then returns the error's detail.
        let rejection = |config: RedisConfig| -> Result<String, Box<dyn std::error::Error>> {
            let error = RedisClient::new(config)
                .err()
                .ok_or("invalid configuration was accepted")?;
            assert_eq!(error.kind(), redis::ErrorKind::InvalidClientConfig);
            let message = error.to_string();
            assert!(message.starts_with("invalid Redis client configuration"));
            let detail = error.detail().ok_or("the error names no failed check")?;
            for text in [message.as_str(), detail] {
                assert!(!text.contains("bounds-user"));
                assert!(!text.contains("bounds-password"));
            }
            Ok(detail.to_owned())
        };

        let zero = std::time::Duration::ZERO;
        let oversized_pool = PoolConfig {
            min_idle: Some(11),
            ..Default::default()
        };
        for (base, mut expected) in [
            (
                BaseRedisConfig {
                    connection_timeout: zero.into(),
                    ..Default::default()
                },
                vec!["connection_timeout must be greater than zero"],
            ),
            (
                BaseRedisConfig {
                    response_timeout: zero.into(),
                    ..Default::default()
                },
                vec!["response_timeout must be greater than zero"],
            ),
            (
                BaseRedisConfig {
                    pool: oversized_pool.clone(),
                    ..Default::default()
                },
                vec!["min_idle must be less than or equal to max_size"],
            ),
            (
                BaseRedisConfig {
                    connection_timeout: zero.into(),
                    response_timeout: zero.into(),
                    pool: oversized_pool,
                },
                vec![
                    "connection_timeout must be greater than zero",
                    "response_timeout must be greater than zero",
                    "min_idle must be less than or equal to max_size",
                ],
            ),
        ] {
            expected.sort_unstable();
            for config in topologies(&url, &base) {
                let detail = rejection(config)?;
                let mut messages: Vec<_> = detail.split("; ").collect();
                messages.sort_unstable();
                assert_eq!(messages, expected);
            }
        }
        // redis-rs words these reasons. Each invalid URL carries the credentials.
        for (invalid_url, reason) in [
            (
                format!("http://bounds-user:bounds-password@{address}"),
                "URL provided is not a redis URL",
            ),
            (
                format!("redis://bounds-user:bounds-password@{address}/?protocol=resp9"),
                "Invalid protocol version",
            ),
            (
                format!("redis://bounds-user:bounds-password%FF@{address}"),
                "Password is not valid UTF-8 string",
            ),
        ] {
            for config in topologies(&invalid_url.parse()?, &BaseRedisConfig::default()) {
                let detail = rejection(config)?;
                assert!(detail.contains(reason), "{detail}");
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn valid_configuration() -> Result<(), Box<dyn std::error::Error>> {
        let parser = ConfigParser::<RedisConfig>::builder().build()?;
        for yaml in [
            indoc! {"{}"},
            indoc! {"cluster: { urls: [redis://localhost:6379] }"},
            indoc! {"
                pool: { max_size: 1, min_idle: 1 }
                connection_timeout: 1ns
                response_timeout: 1ns
            "},
            indoc! {"
                cluster: { urls: [redis://localhost:6379] }
                pool: { max_size: 1, min_idle: 1 }
                connection_timeout: 1ns
                response_timeout: 1ns
            "},
            indoc! {"pool: { max_size: 1, min_idle: 0 }"},
            indoc! {"pool: { max_size: 1, min_idle: null }"},
            indoc! {"
                cluster: { urls: [redis://localhost:6379] }
                pool: { max_size: 1, min_idle: 0 }
            "},
            indoc! {"
                cluster: { urls: [redis://localhost:6379] }
                pool: { max_size: 1, min_idle: null }
            "},
        ] {
            RedisClient::new(parser.parse_yaml(yaml)?)?;
        }
        Ok(())
    }

    struct NoopConnection;
    /// A noop connection manager that immediately returns a mock connection object.
    struct NoopManager;
    impl bb8::ManageConnection for NoopManager {
        type Connection = NoopConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            Ok(NoopConnection)
        }

        async fn is_valid(&self, _conn: &mut Self::Connection) -> Result<(), Self::Error> {
            Ok(())
        }

        fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
            false
        }
    }

    #[tokio::test]
    async fn pool_config_propagates() {
        let config = ConfigParser::<PoolConfig>::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc! {r#"
                max_size: 5
                min_idle: 2
            "#})
            .expect("should parse");

        let pool = configure_pool(config).build_unchecked(NoopManager);

        assert_eq!(pool.config().max_size, 5);
        assert_eq!(pool.config().min_idle, Some(2));
    }
}
