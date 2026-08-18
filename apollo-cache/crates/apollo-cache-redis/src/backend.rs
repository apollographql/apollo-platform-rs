use apollo_redis_client::RedisClient;
use apollo_redis_client::redis;

use crate::cache::{Cache, Error};

/// Redis-backed cache with optional key namespacing and TTL reset on read.
///
/// Construct via [`RedisCacheConfig::build`](crate::RedisCacheConfig::build).
pub struct RedisCache {
    name: String,
    client: RedisClient,
    ttl_secs: u64,
    reset_ttl_on_get: bool,
    /// Pre-computed key prefix stored as bytes. Format: `$namespace:$name:$key_prefix:`
    /// with any absent parts (namespace, key_prefix) omitted along with their trailing colon.
    key_prefix: Vec<u8>,
}

impl RedisCache {
    pub(crate) fn new(
        name: String,
        client: RedisClient,
        ttl_secs: u64,
        reset_ttl_on_get: bool,
        key_prefix: Vec<u8>,
    ) -> Self {
        Self {
            name,
            client,
            ttl_secs,
            reset_ttl_on_get,
            key_prefix,
        }
    }

    /// Returns the cache name supplied at construction.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn full_key(&self, key: &[u8]) -> Vec<u8> {
        let mut full = self.key_prefix.clone();
        full.extend_from_slice(key);
        full
    }
}

/// Builds the byte-string prefix prepended to every cache key.
///
/// Format: `[$namespace:]$name:[$key_prefix:]` — namespace and key_prefix are omitted
/// (along with their trailing colon) when absent.
pub(crate) fn build_key_prefix(
    namespace: Option<&str>,
    name: &str,
    key_prefix: Option<&str>,
) -> Vec<u8> {
    let mut prefix = Vec::new();
    if let Some(ns) = namespace {
        prefix.extend_from_slice(ns.as_bytes());
        prefix.push(b':');
    }
    prefix.extend_from_slice(name.as_bytes());
    prefix.push(b':');
    if let Some(kp) = key_prefix {
        prefix.extend_from_slice(kp.as_bytes());
        prefix.push(b':');
    }
    prefix
}

fn backend_err(e: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Backend {
        source: Box::new(e),
    }
}

impl Cache for RedisCache {
    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        let full_key = self.full_key(key);
        let mut conn = self.client.get().await.map_err(backend_err)?;
        let value: Option<Vec<u8>> = redis::cmd("GET")
            .arg(&full_key)
            .query_async(&mut conn)
            .await
            .map_err(backend_err)?;
        if value.is_some() && self.reset_ttl_on_get {
            // Refresh the TTL on a cache hit. A failure here is harmless — the value was
            // already retrieved — so we silently ignore it.
            let _: redis::RedisResult<bool> = redis::cmd("EXPIRE")
                .arg(&full_key)
                .arg(self.ttl_secs)
                .query_async(&mut conn)
                .await;
        }
        Ok(value)
    }

    async fn set(&self, key: &[u8], value: Vec<u8>) -> Result<(), Error> {
        let full_key = self.full_key(key);
        let mut conn = self.client.get().await.map_err(backend_err)?;
        redis::cmd("SET")
            .arg(&full_key)
            .arg(value)
            .arg("EX")
            .arg(self.ttl_secs)
            .query_async::<()>(&mut conn)
            .await
            .map_err(backend_err)
    }
}

#[cfg(test)]
mod tests {
    use super::build_key_prefix;

    #[test]
    fn key_prefix_name_only() {
        let prefix = build_key_prefix(None, "my_cache", None);
        assert_eq!(prefix, b"my_cache:");
    }

    #[test]
    fn key_prefix_with_namespace() {
        let prefix = build_key_prefix(Some("myapp"), "my_cache", None);
        assert_eq!(prefix, b"myapp:my_cache:");
    }

    #[test]
    fn key_prefix_with_key_prefix() {
        let prefix = build_key_prefix(None, "my_cache", Some("v2"));
        assert_eq!(prefix, b"my_cache:v2:");
    }

    #[test]
    fn key_prefix_all_parts() {
        let prefix = build_key_prefix(Some("ns"), "cache", Some("v1"));
        assert_eq!(prefix, b"ns:cache:v1:");
    }
}
