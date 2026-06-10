//! Unified client interface for Apollo platform.
//!
//! ## Feature Flags
//!
//! - `http` - HTTP/REST client
//! - `redis` - Redis client
//! - `full` - All clients

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "http")]
pub use apollo_http_client as http;

#[cfg(feature = "redis")]
pub use apollo_redis_client as redis;
