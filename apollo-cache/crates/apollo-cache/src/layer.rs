use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use tower::{Layer, Service, ServiceExt as _};

use crate::Cache;

/// Tower [`Layer`] that wraps a service with a cache backend.
///
/// On each request the layer checks the cache first. A hit returns the stored response without
/// calling the inner service. A miss calls the inner service, stores the response, then returns
/// it.
///
/// Construct via [`ServiceBuilderExt::cache`](crate::ServiceBuilderExt::cache) rather than
/// directly.
///
/// # Multi-tier caches
///
/// Stack multiple `.cache(…)` calls to build a multi-tier cache. The outermost layer is checked
/// first; on a miss it falls through to the next layer (or the inner service). A response
/// populated by an inner tier is written back into all outer tiers on its way out.
pub struct CacheLayer<C> {
    cache: Arc<C>,
}

impl<C> CacheLayer<C> {
    /// Creates a new `CacheLayer` wrapping the given backend.
    pub fn new(cache: C) -> Self {
        Self {
            cache: Arc::new(cache),
        }
    }
}

impl<C> Clone for CacheLayer<C> {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
        }
    }
}

impl<C, S> Layer<S> for CacheLayer<C> {
    type Service = CacheService<C, S>;

    fn layer(&self, inner: S) -> Self::Service {
        CacheService {
            cache: Arc::clone(&self.cache),
            inner,
        }
    }
}

/// Tower [`Service`] produced by [`CacheLayer`].
///
/// See [`CacheLayer`] for usage.
pub struct CacheService<C, S> {
    cache: Arc<C>,
    inner: S,
}

impl<C, S: Clone> Clone for CacheService<C, S> {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            inner: self.inner.clone(),
        }
    }
}

impl<C, S> Service<C::Request> for CacheService<C, S>
where
    C: Cache,
    S: Service<C::Request, Response = C::Response> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = C::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: C::Request) -> Self::Future {
        let cache = Arc::clone(&self.cache);
        // Clone the inner service so it can be moved into the async block. poll_ready was already
        // called on self.inner above; the clone is used with oneshot, which calls poll_ready again
        // on the clone before dispatching.
        let inner = self.inner.clone();

        Box::pin(async move {
            if let Some(cached) = cache.get(&req).await {
                return Ok(cached);
            }
            let key = req.clone();
            let response = inner.oneshot(req).await?;
            cache.set(&key, response.clone()).await;
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use tower::{ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::Cache;

    /// A simple in-process cache backed by a `HashMap`, used for tests only.
    #[derive(Clone)]
    struct MapCache {
        store: Arc<Mutex<HashMap<u32, String>>>,
        gets: Arc<Mutex<u32>>,
        sets: Arc<Mutex<u32>>,
    }

    impl MapCache {
        fn new() -> Self {
            Self {
                store: Arc::new(Mutex::new(HashMap::new())),
                gets: Arc::new(Mutex::new(0)),
                sets: Arc::new(Mutex::new(0)),
            }
        }

        fn get_count(&self) -> u32 {
            *self.gets.lock().unwrap()
        }

        fn set_count(&self) -> u32 {
            *self.sets.lock().unwrap()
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
            *self.sets.lock().unwrap() += 1;
            self.store.lock().unwrap().insert(*request, response);
        }
    }

    /// A counting inner service that records how many times it was called.
    #[derive(Clone)]
    struct CountingService {
        calls: Arc<Mutex<u32>>,
    }

    impl CountingService {
        fn new() -> Self {
            Self {
                calls: Arc::new(Mutex::new(0)),
            }
        }

        fn call_count(&self) -> u32 {
            *self.calls.lock().unwrap()
        }
    }

    impl Service<u32> for CountingService {
        type Response = String;
        type Error = Infallible;
        type Future = std::future::Ready<Result<String, Infallible>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, req: u32) -> Self::Future {
            *self.calls.lock().unwrap() += 1;
            std::future::ready(Ok(req.to_string()))
        }
    }

    #[tokio::test]
    async fn cache_miss_calls_inner_and_populates_cache() {
        let cache = MapCache::new();
        let inner = CountingService::new();

        let mut svc = ServiceBuilder::new()
            .layer(CacheLayer::new(cache.clone()))
            .service(inner.clone());

        let response = svc.ready().await.unwrap().call(42).await.unwrap();

        assert_eq!(response, "42");
        assert_eq!(inner.call_count(), 1, "inner called once on miss");
        assert_eq!(cache.set_count(), 1, "response stored in cache");
        assert_eq!(cache.get_count(), 1, "cache read from once (cache miss)");
    }

    #[tokio::test]
    async fn cache_hit_skips_inner_service() {
        let cache = MapCache::new();
        let inner = CountingService::new();

        let mut svc = ServiceBuilder::new()
            .layer(CacheLayer::new(cache.clone()))
            .service(inner.clone());

        // First call: miss → populates cache
        svc.ready().await.unwrap().call(7).await.unwrap();
        // Second call: hit → inner not called again
        let response = svc.ready().await.unwrap().call(7).await.unwrap();

        assert_eq!(response, "7");
        assert_eq!(inner.call_count(), 1, "inner called only once");
        assert_eq!(cache.set_count(), 1, "cache written only once");
        assert_eq!(
            cache.get_count(),
            2,
            "cache read from twice - 1 miss, 1 hit"
        );
    }

    #[tokio::test]
    async fn different_requests_cached_independently() {
        let cache = MapCache::new();
        let inner = CountingService::new();

        let mut svc = ServiceBuilder::new()
            .layer(CacheLayer::new(cache.clone()))
            .service(inner.clone());

        svc.ready().await.unwrap().call(1).await.unwrap();
        svc.ready().await.unwrap().call(2).await.unwrap();
        // Repeat both — both should be hits
        svc.ready().await.unwrap().call(1).await.unwrap();
        svc.ready().await.unwrap().call(2).await.unwrap();

        assert_eq!(
            inner.call_count(),
            2,
            "inner called once per unique request"
        );
        assert_eq!(cache.set_count(), 2, "cache written to twice");
        assert_eq!(
            cache.get_count(),
            4,
            "cache read from four times - 2 misses, 2 hits"
        );
    }

    #[tokio::test]
    async fn multi_tier_cache_hits_outer_layer_first() {
        let l1 = MapCache::new();
        let l2 = MapCache::new();
        let inner = CountingService::new();

        let mut svc = ServiceBuilder::new()
            .layer(CacheLayer::new(l1.clone()))
            .layer(CacheLayer::new(l2.clone()))
            .service(inner.clone());

        // First call: both tiers miss → inner called, both tiers populated
        svc.ready().await.unwrap().call(5).await.unwrap();
        assert_eq!(inner.call_count(), 1);
        assert_eq!(l1.set_count(), 1, "L1 populated on miss");
        assert_eq!(l2.set_count(), 1, "L2 populated on miss");

        // Second call: L1 hits → L2 and inner not reached
        svc.ready().await.unwrap().call(5).await.unwrap();
        assert_eq!(inner.call_count(), 1, "inner not called on L1 hit");
        assert_eq!(l2.get_count(), 1, "L2 get not called on L1 hit");
        assert_eq!(l2.set_count(), 1, "L2 not written on L1 hit");
    }
}
