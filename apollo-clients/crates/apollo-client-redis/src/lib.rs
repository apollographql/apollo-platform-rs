//! Observability-enabled Redis/Valkey client utilities for Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use crate::semconv::PoolMetrics;
use crate::semconv::WithConnectionTelemetry;
use bb8::Pool;
use std::sync::Arc;

mod config;
mod semconv;

pub use config::RedisConfig;
/// The underlying redis client library.
pub use redis;

/// A Redis client for any kind of Redis connection, including Cluster and Sentinel deployments.
#[derive(Clone)]
pub struct RedisClient {
    pool: Pool<WithConnectionTelemetry<redis::Client>>,
    metrics: Arc<PoolMetrics>,
}

impl RedisClient {
    pub fn new(config: RedisConfig) -> Self {
        let client = redis::Client::open("redis://localhost").unwrap();
        let client = WithConnectionTelemetry::new(client);

        let pool = Pool::builder().build_unchecked(client);
        let metrics = Arc::new(PoolMetrics::new(pool.clone()));

        Self { pool, metrics }
    }
}
