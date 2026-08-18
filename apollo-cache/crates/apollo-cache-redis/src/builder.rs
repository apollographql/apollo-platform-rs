use tower::ServiceBuilder;
use tower::layer::util::Stack;

use crate::Cache;
use crate::layer::RedisCacheLayer;

/// Shorthand for the [`ServiceBuilder`] type produced by [`ServiceBuilderExt::cache_in_redis`].
pub type RedisCacheStack<C, K, E, D, Req, Res, L> =
    ServiceBuilder<Stack<RedisCacheLayer<C, K, E, D, Req, Res>, L>>;

mod private {
    pub trait Sealed {}
    impl<L> Sealed for tower::ServiceBuilder<L> {}
}

/// Extension methods on [`tower::ServiceBuilder`].
///
/// This trait is sealed; downstream crates cannot implement it.
pub trait ServiceBuilderExt<L>: private::Sealed {
    /// Wrap the inner service with a Redis-backed cache.
    ///
    /// Requests are converted to cache keys by `key_fn`. Responses are encoded for
    /// storage by `encode_fn` and decoded on retrieval by `decode_fn`. See
    /// [`key_extractors`](crate::key_extractors) and
    /// [`value_encoders`](crate::value_encoders) for built-in choices.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_cache_redis::{
    ///     Cache, Error, RedisCacheService, ServiceBuilderExt as _, key_extractors,
    ///     value_encoders,
    /// };
    /// use std::convert::Infallible;
    /// use tower::ServiceBuilder;
    ///
    /// # struct MyCache;
    /// # impl Cache for MyCache {
    /// #     async fn get(&self, _: &[u8]) -> Result<Option<Vec<u8>>, Error> { Ok(None) }
    /// #     async fn set(&self, _: &[u8], _: Vec<u8>) -> Result<(), Error> { Ok(()) }
    /// # }
    /// # let cache = MyCache;
    /// let _svc: RedisCacheService<MyCache, _, _, _, _, u32, String> = ServiceBuilder::new()
    ///     .cache_in_redis(
    ///         "my_cache",
    ///         cache,
    ///         key_extractors::serialize_sha3,
    ///         value_encoders::json_encode,
    ///         value_encoders::json_decode,
    ///     )
    ///     .service(tower::service_fn(|req: u32| async move {
    ///         Ok::<String, Infallible>(req.to_string())
    ///     }));
    /// ```
    fn cache_in_redis<C, K, E, D, Req, Res>(
        self,
        name: impl Into<String>,
        cache: C,
        key_fn: K,
        encode_fn: E,
        decode_fn: D,
    ) -> RedisCacheStack<C, K, E, D, Req, Res, L>
    where
        C: Cache,
        K: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
        E: Fn(&Res) -> Vec<u8> + Clone + Send + Sync + 'static,
        D: Fn(&[u8]) -> Result<Res, Box<dyn std::error::Error + Send + Sync>>
            + Clone
            + Send
            + Sync
            + 'static,
        Req: Send + 'static,
        Res: Send + 'static;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn cache_in_redis<C, K, E, D, Req, Res>(
        self,
        name: impl Into<String>,
        cache: C,
        key_fn: K,
        encode_fn: E,
        decode_fn: D,
    ) -> RedisCacheStack<C, K, E, D, Req, Res, L>
    where
        C: Cache,
        K: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
        E: Fn(&Res) -> Vec<u8> + Clone + Send + Sync + 'static,
        D: Fn(&[u8]) -> Result<Res, Box<dyn std::error::Error + Send + Sync>>
            + Clone
            + Send
            + Sync
            + 'static,
        Req: Send + 'static,
        Res: Send + 'static,
    {
        self.layer(RedisCacheLayer::new(
            name, cache, key_fn, encode_fn, decode_fn,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::convert::Infallible;
    use std::sync::Mutex;

    use tower::{Service as _, ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::key_extractors::serialize_sha3;
    use crate::value_encoders::{json_decode, json_encode};
    use crate::{Cache, Error};

    struct FakeCache {
        store: Mutex<HashMap<Vec<u8>, Vec<u8>>>,
    }

    impl FakeCache {
        fn new() -> Self {
            Self {
                store: Mutex::new(HashMap::new()),
            }
        }
    }

    impl Cache for FakeCache {
        async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
            Ok(self.store.lock().unwrap().get(key).cloned())
        }

        async fn set(&self, key: &[u8], value: Vec<u8>) -> Result<(), Error> {
            self.store.lock().unwrap().insert(key.to_vec(), value);
            Ok(())
        }
    }

    #[tokio::test]
    async fn cache_in_redis_hit_and_miss() {
        let mut svc = ServiceBuilder::new()
            .cache_in_redis(
                "test",
                FakeCache::new(),
                serialize_sha3,
                json_encode,
                json_decode,
            )
            .service(tower::service_fn(|req: u32| async move {
                Ok::<String, Infallible>(req.to_string())
            }));

        // Miss — inner is called.
        let r1 = svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_eq!(r1, "1");

        // Hit — returns cached value without calling inner again.
        let r2 = svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_eq!(r2, "1");

        // Different key — miss again.
        let r3 = svc.ready().await.unwrap().call(2u32).await.unwrap();
        assert_eq!(r3, "2");
    }
}
