use tower::ServiceBuilder;
use tower::layer::util::Stack;

use crate::Cache;
use crate::layer::CacheLayer;

mod private {
    pub trait Sealed {}
    impl<L> Sealed for tower::ServiceBuilder<L> {}
}

/// Extension methods on [`tower::ServiceBuilder`].
///
/// This trait is sealed; downstream crates cannot implement it.
pub trait ServiceBuilderExt<L>: private::Sealed {
    /// Adds a cache layer in front of the next service in the chain.
    ///
    /// On each request the layer checks the cache first. A hit returns the stored response
    /// without calling the inner service. A miss calls the inner service, stores the response,
    /// then returns it.
    ///
    /// Stack multiple `.cache(…)` calls to build a multi-tier cache. The outermost layer is
    /// checked first; on a miss it falls through to the next cache (or the inner service). A
    /// response from an inner tier is written back into all outer tiers as it propagates out.
    ///
    /// # Cache key correctness
    ///
    /// The cache key is derived from the full request value. Every input the inner service
    /// uses must be part of the request type — see the [crate-level documentation](crate) for
    /// why this matters.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use apollo_cache::ServiceBuilderExt as _;
    /// use tower::ServiceBuilder;
    ///
    /// # async fn example<L1, L2, S>(l1: L1, l2: L2, inner: S)
    /// # where
    /// #   L1: apollo_cache::Cache<Request = u32, Response = String>,
    /// #   L2: apollo_cache::Cache<Request = u32, Response = String>,
    /// #   S: tower::Service<u32, Response = String, Error = std::convert::Infallible> + Clone + Send + 'static,
    /// #   S::Future: Send + 'static,
    /// # {
    /// // L1 is checked first; a miss falls through to L2, then to inner.
    /// let svc = ServiceBuilder::new()
    ///     .cache(l1)
    ///     .cache(l2)
    ///     .service(inner);
    /// # }
    /// ```
    fn cache<C>(self, cache: C) -> ServiceBuilder<Stack<CacheLayer<C>, L>>
    where
        C: Cache;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn cache<C>(self, cache: C) -> ServiceBuilder<Stack<CacheLayer<C>, L>>
    where
        C: Cache,
    {
        self.layer(CacheLayer::new(cache))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use tower::{Service as _, ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::Cache;

    #[derive(Clone)]
    struct MapCache {
        store: Arc<Mutex<HashMap<u32, String>>>,
        gets: Arc<Mutex<u32>>,
    }

    impl MapCache {
        fn new() -> Self {
            Self {
                store: Arc::new(Mutex::new(HashMap::new())),
                gets: Arc::new(Mutex::new(0)),
            }
        }

        fn get_count(&self) -> u32 {
            *self.gets.lock().unwrap()
        }
    }

    impl Cache for MapCache {
        type Request = u32;
        type Response = String;

        async fn get(&self, request: &u32) -> Option<String> {
            *self.gets.lock().unwrap() += 1;
            self.store.lock().unwrap().get(request).cloned()
        }

        async fn set(&self, request: &u32, response: String) {
            self.store.lock().unwrap().insert(*request, response);
        }
    }

    #[tokio::test]
    async fn cache_builder_method_adds_layer() {
        let cache = MapCache::new();

        let inner =
            tower::service_fn(|req: u32| async move { Ok::<String, Infallible>(req.to_string()) });

        let mut svc = ServiceBuilder::new().cache(cache.clone()).service(inner);

        let response = svc.ready().await.unwrap().call(3).await.unwrap();
        assert_eq!(response, "3");

        // Second call: cache hit, get called twice total (once per call), inner not invoked again.
        let response = svc.ready().await.unwrap().call(3).await.unwrap();
        assert_eq!(response, "3");
        assert_eq!(cache.get_count(), 2, "get called once per request");
    }

    #[tokio::test]
    async fn two_cache_layers_via_builder() {
        let l1 = MapCache::new();
        let l2 = MapCache::new();

        let inner =
            tower::service_fn(|req: u32| async move { Ok::<String, Infallible>(req.to_string()) });

        let mut svc = ServiceBuilder::new()
            .cache(l1.clone())
            .cache(l2.clone())
            .service(inner);

        // First call: both tiers miss — each tier's get is called once.
        svc.ready().await.unwrap().call(9).await.unwrap();
        assert_eq!(l1.get_count(), 1);
        assert_eq!(l2.get_count(), 1);

        // Second call: L1 hits — L2's get is not called.
        svc.ready().await.unwrap().call(9).await.unwrap();
        assert_eq!(l1.get_count(), 2, "L1 get called on second request");
        assert_eq!(l2.get_count(), 1, "L2 get not called on L1 hit");
    }
}
