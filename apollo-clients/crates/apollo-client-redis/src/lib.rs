//! Observability-enabled Redis/Valkey client utilities for Apollo platform.
//!
//! Provides a connection pool in [`RedisClient`] that abstracts over regular and cluster
//! deployments, and that adds observability. It wraps a [bb8] connection pool, which is somewhat
//! visible in the public API. bb8 could not be used directly because it does not support the
//! required observability hooks (yet).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::sync::Arc;
use std::sync::LazyLock;

use crate::pool::Pool;
use crate::pool::WithConnectionTelemetry;
use crate::config::RedisConfig;

pub mod config;
mod pool;
mod semconv;

use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute;
/// The underlying redis client library.
pub use redis;

// XXX(@goto-bus-stop): or should this be redis-rs version?
static LIBRARY_NAME: LazyLock<Arc<str>> = LazyLock::new(|| {
    Arc::from(format!(
        "{}:{}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    ))
});

// TODO(@goto-bus-stop)
// pub enum RedisConnection {
//     Single(redis::aio::MultiplexedConnection),
//     Cluster(redis::cluster_async::ClusterConnection<redis::aio::MultiplexedConnection>),
// }

type RedisClientManager = WithConnectionTelemetry<redis::Client>;

/// A telemetry-enabled wrapper for [`bb8::PooledConnection`]s.
pub type PooledConnection<'a> = pool::PooledConnection<'a, RedisClientManager>;

/// A telemetry-enabled Redis client pool for any kind of Redis connection, including Cluster deployments.
#[derive(Clone)]
pub struct RedisClient {
    pool: Pool<RedisClientManager>,
}

impl RedisClient {
    /// Create a Redis client. This does *not* establish connections.
    pub fn new(config: RedisConfig) -> Self {
        let pool_name = config.default_pool_name();

        let client = if config.is_cluster() {
            let builder = redis::cluster::ClusterClient::builder(
                config.cluster.urls.into_iter().map(|url| (*url).clone()),
            );
            let builder = if config.cluster.read_from_replicas {
                builder.read_from_replicas()
            } else {
                builder
            };
            let _client = builder.build().expect("TODO(@goto-bus-stop): error handling");
            todo!("not really supported yet")
        } else if let Some(url) = config.url.as_deref() {
            redis::Client::open(url.clone()).expect("TODO(@goto-bus-stop): error handling")
        } else {
            panic!("no redis connection was configured");
        };

        let client = WithConnectionTelemetry::new(client);

        let pool = Pool::new(
            bb8::Pool::builder().build_unchecked(client),
            &pool_name,
            vec![
                KeyValue::new("redis.client.library", LIBRARY_NAME.clone()),
                KeyValue::new(attribute::DB_SYSTEM_NAME, "redis"),
            ],
        );

        Self { pool }
    }

    /// Obtain a connection from the pool. See [bb8::Pool::get].
    pub async fn get(&self) -> Result<PooledConnection<'_>, bb8::RunError<<RedisClientManager as bb8::ManageConnection>::Error>> {
        self.pool.get().await
    }

    /// Obtain a connection from the pool. See [bb8::Pool::get_owned].
    pub async fn get_owned(&self) -> Result<PooledConnection<'static>, bb8::RunError<<RedisClientManager as bb8::ManageConnection>::Error>> {
        self.pool.get_owned().await
    }
}

#[cfg(test)]
mod tests {
    // TODO(@goto-bus-stop): Use testcontainers?
}
