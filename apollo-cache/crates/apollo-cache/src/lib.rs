//! Cache trait and layer for Apollo platform services.
//!
//! This crate provides the core caching abstractions:
//! - Cache trait for different backends
//! - InMemoryCache - LRU, ultra-fast
//! - RedisCache - distributed, persistent
//! - Multi-tier caching - L1 in-memory + L2 Redis

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use async_trait::async_trait;
use serde::{Serialize, de::DeserializeOwned};

/// Result type for cache operations
pub type CacheResult<T> = Result<T, CacheError>;

/// Error type for cache operations
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    /// Key not found in cache
    #[error("key not found")]
    NotFound,
    /// Serialization error
    #[error("serialization error: {0}")]
    Serialization(String),
    /// Backend error
    #[error("backend error: {0}")]
    Backend(String),
}

/// Core cache trait that all backends must implement
#[async_trait]
pub trait Cache: Send + Sync {
    /// Get a value from the cache
    async fn get<T: DeserializeOwned + Send>(&self, key: &str) -> CacheResult<Option<T>>;

    /// Set a value in the cache with optional TTL in seconds
    async fn set<T: Serialize + Send + Sync>(
        &self,
        key: &str,
        value: &T,
        ttl: Option<u64>,
    ) -> CacheResult<()>;

    /// Delete a value from the cache
    async fn delete(&self, key: &str) -> CacheResult<()>;

    /// Check if a key exists
    async fn exists(&self, key: &str) -> CacheResult<bool>;
}

/// Cache layer implementation
pub mod layer {
    // TODO: Implement cache layer
}

/// Multi-tier caching
pub mod multi_tier {
    // TODO: Implement L1 + L2 caching
}
