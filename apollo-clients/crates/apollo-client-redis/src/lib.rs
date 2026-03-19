//! Observability-enabled Redis/Valkey client utilities for Apollo platform.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod semconv;

/// The underlying redis client library.
pub use redis;

pub use config::RedisConfig;

/// A Redis client for any kind of Redis connection, including Cluster and Sentinel deployments.
#[derive(Clone)]
pub struct RedisClient {}

impl RedisClient {
    pub fn new(config: RedisConfig) -> Self {
        Self {}
    }
}
