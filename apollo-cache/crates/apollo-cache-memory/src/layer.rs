use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use moka::sync::Cache;
use tower::{Layer, Service, ServiceExt as _};

use crate::InMemoryConfig;

/// Tower [`Layer`] that wraps a service with an in-memory cache.
///
/// Prefer [`ServiceBuilderExt::cache_in_memory`](crate::ServiceBuilderExt::cache_in_memory)
/// for normal use.
///
/// # Multi-tier caches
///
/// Stack multiple cache layers to build a multi-tier cache. The outermost layer is
/// checked first; a miss falls through to the next layer or the inner service.
pub struct InMemoryCacheLayer<Res> {
    config: Arc<InMemoryConfig>,
    _phantom: PhantomData<fn() -> Res>,
}

impl<Res> InMemoryCacheLayer<Res> {
    /// Creates a new `InMemoryCacheLayer` from the given configuration.
    pub fn new(config: InMemoryConfig) -> Self {
        Self {
            config: Arc::new(config),
            _phantom: PhantomData,
        }
    }
}

impl<Res> Clone for InMemoryCacheLayer<Res> {
    fn clone(&self) -> Self {
        Self {
            config: Arc::clone(&self.config),
            _phantom: PhantomData,
        }
    }
}

impl<S, Res> Layer<S> for InMemoryCacheLayer<Res>
where
    Res: Clone + Send + Sync + 'static,
{
    type Service = InMemoryCacheService<S, Res>;

    fn layer(&self, inner: S) -> Self::Service {
        InMemoryCacheService {
            cache: Arc::new(Cache::new(self.config.limit)),
            inner,
        }
    }
}

/// Tower [`Service`] produced by [`InMemoryCacheLayer`].
pub struct InMemoryCacheService<S, Res> {
    cache: Arc<Cache<u64, Res>>,
    inner: S,
}

impl<S: Clone, Res> Clone for InMemoryCacheService<S, Res> {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            inner: self.inner.clone(),
        }
    }
}

impl<S, Req, Res> Service<Req> for InMemoryCacheService<S, Res>
where
    S: Service<Req, Response = Res> + Clone + Send + 'static,
    Res: Clone + Send + Sync + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    Req: Hash + Clone + Send + 'static,
{
    type Response = Res;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Res, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let cache = Arc::clone(&self.cache);
        // Clone the inner service so it can be moved into the async block. poll_ready was
        // already called on self.inner; oneshot calls poll_ready again on the clone before
        // dispatching.
        let inner = self.inner.clone();

        Box::pin(async move {
            let key = hash(&req);
            if let Some(cached) = cache.get(&key) {
                return Ok(cached);
            }
            let response = inner.oneshot(req).await?;
            cache.insert(key, response.clone());
            Ok(response)
        })
    }
}

#[cfg(test)]
impl<S, Res: Clone + Send + Sync + 'static> InMemoryCacheService<S, Res> {
    /// Flush all pending moka maintenance tasks (evictions, etc.) synchronously.
    /// Intended for tests only — moka defers these operations by default.
    fn run_pending_tasks(&self) {
        self.cache.run_pending_tasks();
    }

    fn entry_count(&self) -> u64 {
        self.cache.entry_count()
    }
}

fn hash<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use tower::{ServiceBuilder, ServiceExt as _};

    use super::*;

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

    fn test_config() -> InMemoryConfig {
        InMemoryConfig {
            name: "test".to_string(),
            limit: 512,
        }
    }

    #[tokio::test]
    async fn cache_miss_calls_inner_and_populates_cache() {
        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(inner.clone());

        let response = svc.ready().await.unwrap().call(42u32).await.unwrap();

        assert_eq!(response, "42");
        assert_eq!(inner.call_count(), 1);
    }

    #[tokio::test]
    async fn cache_hit_skips_inner_service() {
        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(inner.clone());

        svc.ready().await.unwrap().call(7u32).await.unwrap();
        let response = svc.ready().await.unwrap().call(7u32).await.unwrap();

        assert_eq!(response, "7");
        assert_eq!(
            inner.call_count(),
            1,
            "inner called only once on repeated request"
        );
    }

    #[tokio::test]
    async fn different_requests_cached_independently() {
        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(inner.clone());

        svc.ready().await.unwrap().call(1u32).await.unwrap();
        svc.ready().await.unwrap().call(2u32).await.unwrap();
        svc.ready().await.unwrap().call(1u32).await.unwrap();
        svc.ready().await.unwrap().call(2u32).await.unwrap();

        assert_eq!(
            inner.call_count(),
            2,
            "inner called once per unique request"
        );
    }

    #[tokio::test]
    async fn cloned_services_share_cache() {
        let inner = CountingService::new();
        let svc: InMemoryCacheService<CountingService, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(inner.clone());

        // First clone populates the cache
        svc.clone().oneshot(99u32).await.unwrap();
        // Second clone should hit — proving they share the same underlying cache
        svc.clone().oneshot(99u32).await.unwrap();

        assert_eq!(
            inner.call_count(),
            1,
            "cloned services share the same cache"
        );
    }

    #[tokio::test]
    async fn multi_tier_outer_miss_serves_from_inner_without_calling_service() {
        let inner = CountingService::new();

        // Build and populate the inner cache layer independently.
        let inner_cached = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig {
                name: "inner".to_string(),
                limit: 512,
            }))
            .service(inner.clone());
        inner_cached.clone().oneshot(1u32).await.unwrap();
        assert_eq!(
            inner.call_count(),
            1,
            "one inner call to populate inner cache"
        );

        // Wrap with a fresh outer cache — outer starts empty, inner already has key 1.
        let mut outer_cached: InMemoryCacheService<_, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig {
                name: "outer".to_string(),
                limit: 512,
            }))
            .service(inner_cached);

        // Outer miss → inner hit: service must not be called again.
        outer_cached
            .ready()
            .await
            .unwrap()
            .call(1u32)
            .await
            .unwrap();
        assert_eq!(
            inner.call_count(),
            1,
            "outer missed but inner served the response; service not called again"
        );

        // Outer is now populated; subsequent requests hit the outer layer.
        outer_cached
            .ready()
            .await
            .unwrap()
            .call(1u32)
            .await
            .unwrap();
        assert_eq!(inner.call_count(), 1, "outer cache hit on third request");
    }

    #[tokio::test]
    async fn eviction_respects_limit() {
        let limit = 10u64;
        let inner = CountingService::new();
        let config = InMemoryConfig {
            name: "test".to_string(),
            limit,
        };
        let mut svc: InMemoryCacheService<CountingService, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(config))
            .service(inner.clone());

        // Insert 5x the limit in unique entries.
        for i in 0u32..(limit as u32 * 5) {
            svc.ready().await.unwrap().call(i).await.unwrap();
        }
        // moka defers eviction; flush before checking.
        svc.run_pending_tasks();

        assert!(
            svc.entry_count() <= limit,
            "cache must not exceed its limit after eviction: entry_count={}, limit={limit}",
            svc.entry_count(),
        );
    }
}
