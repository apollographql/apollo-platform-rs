use serde::Serialize;
use serde::de::DeserializeOwned;
use tower::ServiceBuilder;
use tower::layer::util::Stack;

use crate::Cache;
use crate::layer::RedisCacheLayer;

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
    /// Requests are converted to cache keys by `key_fn`. See the
    /// [`key_extractors`](crate::key_extractors) module for built-in choices
    /// and guidance on writing a custom one.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_cache_redis::{
    ///     Cache, Error, RedisCacheService, ServiceBuilderExt as _, key_extractors,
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
    /// let _svc: RedisCacheService<MyCache, _, _, u32, String> = ServiceBuilder::new()
    ///     .cache_in_redis(cache, key_extractors::serialize_sha3, "my_cache")
    ///     .service(tower::service_fn(|req: u32| async move {
    ///         Ok::<String, Infallible>(req.to_string())
    ///     }));
    /// ```
    fn cache_in_redis<C, F, Req, Res>(
        self,
        cache: C,
        key_fn: F,
        name: impl Into<String>,
    ) -> ServiceBuilder<Stack<RedisCacheLayer<C, F, Req, Res>, L>>
    where
        C: Cache,
        F: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
        Req: Send + 'static,
        Res: Serialize + DeserializeOwned + Send + 'static;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn cache_in_redis<C, F, Req, Res>(
        self,
        cache: C,
        key_fn: F,
        name: impl Into<String>,
    ) -> ServiceBuilder<Stack<RedisCacheLayer<C, F, Req, Res>, L>>
    where
        C: Cache,
        F: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
        Req: Send + 'static,
        Res: Serialize + DeserializeOwned + Send + 'static,
    {
        self.layer(RedisCacheLayer::new(cache, key_fn, name))
    }
}
