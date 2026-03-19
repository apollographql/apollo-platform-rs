//! Observability-enabled Redis/Valkey client utilities for Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::sync::Arc;
use std::sync::LazyLock;

use crate::pool::Pool;
use crate::pool::WithConnectionTelemetry;

mod config;
mod pool;
mod semconv;

pub use config::RedisConfig;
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

/// A Redis client for any kind of Redis connection, including Cluster and Sentinel deployments.
#[derive(Clone)]
pub struct RedisClient {
    pool: Pool<WithConnectionTelemetry<redis::Client>>,
}

impl RedisClient {
    pub fn new(config: RedisConfig) -> Self {
        let client = redis::Client::open("redis://localhost").unwrap();
        let client = WithConnectionTelemetry::new(client);

        // TODO: fill in the actual values
        let pool_name = "server.address:server.port/db.namespace";

        let pool = Pool::new(
            bb8::Pool::builder().build_unchecked(client),
            pool_name,
            vec![
                KeyValue::new("redis.client.library", LIBRARY_NAME.clone()),
                KeyValue::new(attribute::DB_SYSTEM_NAME, "redis"),
            ],
        );

        Self { pool }
    }
}
