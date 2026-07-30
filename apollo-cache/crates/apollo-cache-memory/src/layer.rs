use std::future::Future;
use std::hash::Hash;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use apollo_opentelemetry::metrics::{GaugeExt as _, HistogramExt as _, PollGuard};
use apollo_opentelemetry::{default_instrumentation_scope, span, span_attr};
use moka::sync::Cache;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use tower::{Layer, Service, ServiceExt as _};

const CACHE_TYPE: &str = "memory";
const LOOKUP_SPAN: &str = "apollo.platform.cache.lookup";
const LOOKUP_DURATION: &str = "apollo.platform.cache.lookup.duration";
const SIZE: &str = "apollo.platform.cache.memory.size";
const SIZE_POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Tower [`Layer`] that wraps a service with an in-memory cache.
///
/// Prefer [`ServiceBuilderExt::cache_in_memory`](crate::ServiceBuilderExt::cache_in_memory)
/// for normal use.
///
/// The cache is created when the layer is constructed and shared across every service the
/// layer produces. Use [`with_cache`](Self::with_cache) to supply a pre-built cache — for
/// example, to hand an already-populated cache to a freshly-created service.
///
/// # Multi-tier caches
///
/// Stack multiple cache layers to build a multi-tier cache. The outermost layer is
/// checked first; a miss falls through to the next layer or the inner service.
pub struct InMemoryCacheLayer<Req, Res> {
    cache: Arc<Cache<Req, Res>>,
    name: String,
    duration: Histogram<f64>,
    _size_guard: Arc<PollGuard>,
}

impl<Req, Res> InMemoryCacheLayer<Req, Res>
where
    Req: Hash + Eq + Send + Sync + 'static,
    Res: Clone + Send + Sync + 'static,
{
    /// Creates a new `InMemoryCacheLayer` from the given configuration.
    pub fn new<const DEFAULT_LIMIT: u64>(config: crate::InMemoryConfig<DEFAULT_LIMIT>) -> Self {
        let limit = config.resolved_limit();
        Self::build(config.name, Arc::new(Cache::new(limit)))
    }
}

impl<Req, Res> InMemoryCacheLayer<Req, Res>
where
    Req: Send + Sync + 'static,
    Res: Send + Sync + 'static,
{
    /// Creates a new `InMemoryCacheLayer` backed by the given pre-built cache.
    ///
    /// Use this to share a cache across multiple layers, or to supply an already-populated
    /// cache when creating a replacement service.
    pub fn with_cache(name: String, cache: Arc<Cache<Req, Res>>) -> Self {
        Self::build(name, cache)
    }

    fn build(name: String, cache: Arc<Cache<Req, Res>>) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        let duration = meter.f64_histogram(LOOKUP_DURATION).with_unit("s").build();

        let cache_for_gauge = cache.clone();
        let name_for_gauge = name.clone();
        let size_guard = Arc::new(meter.u64_gauge(SIZE).build().poll(
            SIZE_POLL_INTERVAL,
            move |observer| {
                observer.observe(
                    cache_for_gauge.entry_count(),
                    &[
                        KeyValue::new("cache.type", CACHE_TYPE),
                        KeyValue::new("cache.name", name_for_gauge.clone()),
                    ],
                );
            },
        ));

        Self {
            cache,
            name,
            duration,
            _size_guard: size_guard,
        }
    }
}

impl<Req, Res> Clone for InMemoryCacheLayer<Req, Res> {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: self.name.clone(),
            duration: self.duration.clone(),
            _size_guard: Arc::clone(&self._size_guard),
        }
    }
}

impl<S, Req, Res> Layer<S> for InMemoryCacheLayer<Req, Res>
where
    Req: Hash + Eq + Clone + Send + Sync + 'static,
    Res: Clone + Send + Sync + 'static,
{
    type Service = InMemoryCacheService<S, Req, Res>;

    fn layer(&self, inner: S) -> Self::Service {
        InMemoryCacheService {
            cache: Arc::clone(&self.cache),
            name: self.name.clone(),
            duration: self.duration.clone(),
            _size_guard: Arc::clone(&self._size_guard),
            inner,
        }
    }
}

/// Tower [`Service`] produced by [`InMemoryCacheLayer`].
pub struct InMemoryCacheService<S, Req, Res> {
    cache: Arc<Cache<Req, Res>>,
    name: String,
    duration: Histogram<f64>,
    _size_guard: Arc<PollGuard>,
    inner: S,
}

impl<S: Clone, Req, Res> Clone for InMemoryCacheService<S, Req, Res> {
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: self.name.clone(),
            duration: self.duration.clone(),
            _size_guard: Arc::clone(&self._size_guard),
            inner: self.inner.clone(),
        }
    }
}

impl<S, Req, Res> Service<Req> for InMemoryCacheService<S, Req, Res>
where
    S: Service<Req, Response = Res> + Clone + Send + 'static,
    Req: Hash + Eq + Clone + Send + Sync + 'static,
    Res: Clone + Send + Sync + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = Res;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Res, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let cache = self.cache.clone();
        let name = self.name.clone();
        let duration = self.duration.clone();
        // Clone the inner service so it can be moved into the async block. poll_ready was
        // already called on self.inner; oneshot calls poll_ready again on the clone before
        // dispatching.
        let inner = self.inner.clone();

        Box::pin(async move {
            // The span and histogram cover only the cache lookup, not the inner service call.
            let cached = span!(
                LOOKUP_SPAN,
                "cache.type" = CACHE_TYPE,
                "cache.name" = &name,
                async {
                    let mut timer = duration.record_duration_on_drop([
                        KeyValue::new("cache.type", CACHE_TYPE),
                        KeyValue::new("cache.name", name.clone()),
                    ]);
                    if let Some(value) = cache.get(&req) {
                        span_attr!("cache.status" = "hit");
                        timer.set(KeyValue::new("cache.status", "hit"));
                        Some(value)
                    } else {
                        span_attr!("cache.status" = "miss");
                        timer.set(KeyValue::new("cache.status", "miss"));
                        None
                    }
                }
            )
            .await;

            if let Some(value) = cached {
                return Ok(value);
            }

            // Clone req as the cache key before moving it into oneshot.
            let key = req.clone();
            let response = inner.oneshot(req).await?;
            cache.insert(key, response.clone());
            Ok(response)
        })
    }
}

#[cfg(test)]
impl<S, Req, Res> InMemoryCacheService<S, Req, Res>
where
    Req: Hash + Eq + Send + Sync + 'static,
    Res: Clone + Send + Sync + 'static,
{
    /// Flush pending moka maintenance tasks (evictions, etc.); moka defers these by default.
    fn run_pending_tasks(&self) {
        self.cache.run_pending_tasks();
    }

    fn entry_count(&self) -> u64 {
        self.cache.entry_count()
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::{Arc, Mutex};

    use tower::{ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::InMemoryConfig;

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

    /// Counts how many times the wrapped service is called.
    #[derive(Clone)]
    struct CallCounter<S> {
        inner: S,
        count: Arc<Mutex<u32>>,
    }

    impl<S> CallCounter<S> {
        fn new(inner: S) -> (Self, Arc<Mutex<u32>>) {
            let count = Arc::new(Mutex::new(0u32));
            (
                Self {
                    inner,
                    count: Arc::clone(&count),
                },
                count,
            )
        }
    }

    impl<S, Req> Service<Req> for CallCounter<S>
    where
        S: Service<Req>,
    {
        type Response = S::Response;
        type Error = S::Error;
        type Future = S::Future;

        fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            self.inner.poll_ready(cx)
        }

        fn call(&mut self, req: Req) -> Self::Future {
            *self.count.lock().unwrap() += 1;
            self.inner.call(req)
        }
    }

    fn test_config() -> InMemoryConfig<512> {
        InMemoryConfig {
            name: "test".to_string(),
            limit: None,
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

        // Second call with the same request must hit the cache, not the inner service.
        let response = svc.ready().await.unwrap().call(42u32).await.unwrap();
        assert_eq!(response, "42");
        assert_eq!(
            inner.call_count(),
            1,
            "inner must not be called again on cache hit"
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
        assert_eq!(
            inner.call_count(),
            2,
            "cache misses: inner called once per unique request"
        );

        svc.ready().await.unwrap().call(1u32).await.unwrap();
        svc.ready().await.unwrap().call(2u32).await.unwrap();
        assert_eq!(
            inner.call_count(),
            2,
            "cache hits: inner should not have been called"
        );
    }

    #[tokio::test]
    async fn cloned_services_share_cache() {
        let inner = CountingService::new();
        let svc: InMemoryCacheService<CountingService, u32, String> = ServiceBuilder::new()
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
    async fn services_from_same_layer_share_cache() {
        let inner = CountingService::new();
        let layer: InMemoryCacheLayer<u32, String> = InMemoryCacheLayer::new(test_config());

        let mut svc1 = layer.layer(inner.clone());
        let mut svc2 = layer.layer(inner.clone());

        svc1.ready().await.unwrap().call(1u32).await.unwrap();
        // svc2 must see the entry svc1 populated.
        svc2.ready().await.unwrap().call(1u32).await.unwrap();

        assert_eq!(
            inner.call_count(),
            1,
            "services from the same layer share the same cache"
        );
    }

    #[tokio::test]
    async fn with_cache_shares_pre_existing_cache() {
        let inner = CountingService::new();
        let cache: Arc<Cache<u32, String>> = Arc::new(Cache::new(512));

        let mut svc1 = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::with_cache(
                "test".to_string(),
                Arc::clone(&cache),
            ))
            .service(inner.clone());
        let mut svc2 = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::with_cache(
                "test".to_string(),
                Arc::clone(&cache),
            ))
            .service(inner.clone());

        svc1.ready().await.unwrap().call(1u32).await.unwrap();
        // svc2 shares the same Arc<Cache> so it must hit.
        svc2.ready().await.unwrap().call(1u32).await.unwrap();

        assert_eq!(
            inner.call_count(),
            1,
            "services backed by the same Arc<Cache> share state"
        );
    }

    #[tokio::test]
    async fn multi_tier_outer_miss_serves_from_inner_without_calling_service() {
        let inner = CountingService::new();

        // Build and populate the inner cache layer independently.
        let inner_cached = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<512> {
                name: "inner".to_string(),
                limit: None,
            }))
            .service(inner.clone());
        inner_cached.clone().oneshot(1u32).await.unwrap();
        assert_eq!(inner.call_count(), 1, "one call to populate inner cache");

        // Wrap inner_cached in a counter so we can tell whether the outer cache
        // bypasses it entirely on subsequent hits.
        let (counted_inner, inner_cached_calls) = CallCounter::new(inner_cached);

        // Wrap with a fresh outer cache — outer starts empty, inner already has key 1.
        let mut outer_cached: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<512> {
                name: "outer".to_string(),
                limit: None,
            }))
            .service(counted_inner);

        // Outer miss → delegates to inner_cached (which hits) → populates outer.
        outer_cached
            .ready()
            .await
            .unwrap()
            .call(1u32)
            .await
            .unwrap();
        assert_eq!(inner.call_count(), 1, "leaf service not called again");
        assert_eq!(
            *inner_cached_calls.lock().unwrap(),
            1,
            "outer missed: inner cache called once"
        );

        // Outer hit → inner_cached must not be called at all.
        outer_cached
            .ready()
            .await
            .unwrap()
            .call(1u32)
            .await
            .unwrap();
        assert_eq!(inner.call_count(), 1, "leaf service still not called");
        assert_eq!(
            *inner_cached_calls.lock().unwrap(),
            1,
            "outer hit: inner cache must not be called again"
        );
    }

    #[tokio::test]
    async fn eviction_respects_limit() {
        const LIMIT: u64 = 5;
        let inner = CountingService::new();
        let mut svc: InMemoryCacheService<CountingService, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<LIMIT> {
                name: "test".to_string(),
                limit: None,
            }))
            .service(inner.clone());

        // Insert 5x the limit in unique entries.
        for i in 0u32..(LIMIT as u32 * 5) {
            svc.ready().await.unwrap().call(i).await.unwrap();
        }
        // moka defers eviction; flush before checking.
        svc.run_pending_tasks();

        assert!(
            svc.entry_count() <= LIMIT,
            "cache must not exceed its limit after eviction: entry_count={}, limit={LIMIT}",
            svc.entry_count(),
        );
    }

    #[tokio::test]
    async fn lookup_records_miss_then_hit_telemetry() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        let mut svc = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<512> {
                name: "my_cache".to_string(),
                limit: None,
            }))
            .service(CountingService::new());

        // First call misses.
        svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_span!(
            ctx,
            "apollo.platform.cache.lookup",
            "cache.type" = "memory",
            "cache.name" = "my_cache",
            "cache.status" = "miss",
        );
        assert_metric!(
            ctx,
            "apollo.platform.cache.lookup.duration",
            count: 1,
            "cache.type" = "memory",
            "cache.name" = "my_cache",
            "cache.status" = "miss",
        );

        // Second call hits.
        svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_span!(
            ctx,
            "apollo.platform.cache.lookup",
            "cache.type" = "memory",
            "cache.name" = "my_cache",
            "cache.status" = "hit",
        );
        assert_metric!(
            ctx,
            "apollo.platform.cache.lookup.duration",
            count: 1,
            "cache.type" = "memory",
            "cache.name" = "my_cache",
            "cache.status" = "hit",
        );
    }
}
