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
use tower::{Layer, Service};

const CACHE_TYPE: &str = "memory";
const LOOKUP_SPAN: &str = "apollo.platform.cache.lookup";
const LOOKUP_DURATION: &str = "apollo.platform.cache.lookup.duration";
const SIZE: &str = "apollo.platform.cache.memory.size";
const SIZE_POLL_INTERVAL: Duration = Duration::from_secs(10);

/// Tower [`Layer`] that wraps a service with an in-memory cache.
///
/// Prefer [`ServiceBuilderExt::cache_in_memory`](crate::ServiceBuilderExt::cache_in_memory)
/// for normal use.
///
/// The cache is created when the layer is constructed and shared across every service the
/// layer produces. Use [`with_cache`](Self::with_cache) to supply a pre-built cache — for
/// example, to hand an already-populated cache to a freshly-created service.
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
        // Take the poll-ready'd inner service for this call, leaving a fresh clone in its
        // place for the next poll_ready/call cycle.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);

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

            let key = req.clone();
            let response = inner.call(req).await?;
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
    use std::sync::{Arc, Mutex};

    use tower::{ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::InMemoryConfig;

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

    // On a cache miss the cache layer returns a Box<pin async> future that only sends to
    // the mock channel when first polled. Awaiting handle.next_request() before polling
    // that future deadlocks, so miss calls are spawned so both sides progress concurrently.
    // Cache hits resolve without touching the mock, so they can be awaited directly.

    #[tokio::test]
    async fn cache_miss_calls_inner_and_populates_cache() {
        let (mock, mut handle) = tower_test::mock::pair::<u32, String>();
        let (call_counter, count) = CallCounter::new(mock);
        let svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(call_counter);

        // Cache miss — spawn so the async block progresses while the handle is driven.
        let task = tokio::spawn(svc.clone().oneshot(42u32));
        handle
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("42".to_string());
        assert_eq!(task.await.unwrap().unwrap(), "42");
        assert_eq!(*count.lock().unwrap(), 1);

        // Cache hit
        assert_eq!(svc.clone().oneshot(42u32).await.unwrap(), "42");
        assert_eq!(
            *count.lock().unwrap(),
            1,
            "inner must not be called again on cache hit"
        );
    }

    #[tokio::test]
    async fn different_requests_cached_independently() {
        let (mock, mut handle) = tower_test::mock::pair::<u32, String>();
        let (counted, count) = CallCounter::new(mock);
        let svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(counted);

        // Two cache misses
        let task = tokio::spawn(svc.clone().oneshot(1u32));
        handle
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("1".to_string());
        task.await.unwrap().unwrap();

        let task = tokio::spawn(svc.clone().oneshot(2u32));
        handle
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("2".to_string());
        task.await.unwrap().unwrap();

        assert_eq!(
            *count.lock().unwrap(),
            2,
            "cache misses: inner called once per unique request"
        );

        // Two cache hits
        svc.clone().oneshot(1u32).await.unwrap();
        svc.clone().oneshot(2u32).await.unwrap();
        assert_eq!(
            *count.lock().unwrap(),
            2,
            "cache hits: inner should not have been called"
        );
    }

    #[tokio::test]
    async fn cloned_services_share_cache() {
        let (mock, mut handle) = tower_test::mock::pair::<u32, String>();
        let (counted, count) = CallCounter::new(mock);
        let svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(test_config()))
            .service(counted);

        // First clone — cache miss, populates the cache.
        let task = tokio::spawn(svc.clone().oneshot(99u32));
        handle
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("99".to_string());
        task.await.unwrap().unwrap();

        // Second clone — cache hit, inner is not called.
        svc.clone().oneshot(99u32).await.unwrap();

        assert_eq!(
            *count.lock().unwrap(),
            1,
            "cloned services share the same cache"
        );
    }

    #[tokio::test]
    async fn services_from_same_layer_share_cache() {
        let layer: InMemoryCacheLayer<u32, String> = InMemoryCacheLayer::new(test_config());
        let count = Arc::new(Mutex::new(0u32));

        let (mock1, mut handle1) = tower_test::mock::pair::<u32, String>();
        let svc1: InMemoryCacheService<_, u32, String> = layer.clone().layer(CallCounter {
            inner: mock1,
            count: Arc::clone(&count),
        });

        let (mock2, _handle2) = tower_test::mock::pair::<u32, String>();
        let svc2: InMemoryCacheService<_, u32, String> = layer.layer(CallCounter {
            inner: mock2,
            count: Arc::clone(&count),
        });

        // svc1 misses — populates the cache.
        let task = tokio::spawn(svc1.clone().oneshot(1u32));
        handle1
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("1".to_string());
        task.await.unwrap().unwrap();

        // svc2 must see the entry svc1 populated.
        svc2.clone().oneshot(1u32).await.unwrap();

        assert_eq!(
            *count.lock().unwrap(),
            1,
            "services from the same layer share the same cache"
        );
    }

    #[tokio::test]
    async fn with_cache_shares_pre_existing_cache() {
        let cache: Arc<Cache<u32, String>> = Arc::new(Cache::new(512));
        let count = Arc::new(Mutex::new(0u32));

        let (mock1, mut handle1) = tower_test::mock::pair::<u32, String>();
        let svc1: InMemoryCacheService<_, u32, String> =
            InMemoryCacheLayer::with_cache("test".to_string(), Arc::clone(&cache)).layer(
                CallCounter {
                    inner: mock1,
                    count: Arc::clone(&count),
                },
            );

        let (mock2, _handle2) = tower_test::mock::pair::<u32, String>();
        let svc2: InMemoryCacheService<_, u32, String> =
            InMemoryCacheLayer::with_cache("test".to_string(), Arc::clone(&cache)).layer(
                CallCounter {
                    inner: mock2,
                    count: Arc::clone(&count),
                },
            );

        // svc1 misses.
        let task = tokio::spawn(svc1.clone().oneshot(1u32));
        handle1
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("1".to_string());
        task.await.unwrap().unwrap();

        // svc2 shares the same Arc<Cache> so it must hit.
        svc2.clone().oneshot(1u32).await.unwrap();

        assert_eq!(
            *count.lock().unwrap(),
            1,
            "services backed by the same Arc<Cache> share state"
        );
    }

    #[tokio::test]
    async fn eviction_respects_limit() {
        const LIMIT: u64 = 5;
        let (mock, mut handle) = tower_test::mock::pair::<u32, String>();
        let svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<LIMIT> {
                name: "test".to_string(),
                limit: None,
            }))
            .service(mock);

        // Insert 5x the limit in unique entries.
        for i in 0u32..(LIMIT as u32 * 5) {
            let task = tokio::spawn(svc.clone().oneshot(i));
            handle
                .next_request()
                .await
                .unwrap()
                .1
                .send_response(i.to_string());
            task.await.unwrap().unwrap();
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

        let (mock, mut handle) = tower_test::mock::pair::<u32, String>();
        let svc: InMemoryCacheService<_, u32, String> = ServiceBuilder::new()
            .layer(InMemoryCacheLayer::new(InMemoryConfig::<512> {
                name: "my_cache".to_string(),
                limit: None,
            }))
            .service(mock);

        // First call misses.
        let task = tokio::spawn(svc.clone().oneshot(1u32));
        handle
            .next_request()
            .await
            .unwrap()
            .1
            .send_response("1".to_string());
        task.await.unwrap().unwrap();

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
        svc.clone().oneshot(1u32).await.unwrap();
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
