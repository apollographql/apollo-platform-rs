//! Redis-specific semantic conventions-style constants.
//!
//! Reference:
//! - <https://redis.io/docs/latest/develop/clients/observability/>

/// The redis client library reporting the metrics in format: <library_name>:<version>
///
/// See <https://redis.io/docs/latest/develop/clients/observability/#attr-redis.client.library>
pub(crate) const REDIS_CLIENT_LIBRARY: &str = "redis.client.library";
