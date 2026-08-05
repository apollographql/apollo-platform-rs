use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use apollo_opentelemetry::metrics::HistogramExt as _;
use apollo_opentelemetry::{default_instrumentation_scope, span, span_attr};
use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tower::{Layer, Service};

use crate::Cache;

const CACHE_TYPE: &str = "redis";
const LOOKUP_SPAN: &str = "apollo.platform.cache.lookup";
const LOOKUP_DURATION: &str = "apollo.platform.cache.lookup.duration";

/// Tower [`Layer`] that wraps a service with a Redis-backed cache.
///
/// Requests are converted to cache keys by `key_fn`. Cache hits are deserialized and
/// returned without calling the inner service. Misses (or backend errors) fall through
/// to the inner service and its response is written back into the cache.
///
/// Every lookup emits an `apollo.platform.cache.lookup` span and records to the
/// `apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=redis`,
/// `cache.name`, and `cache.status=hit|miss`.
pub struct RedisCacheLayer<C, F, Req, Res> {
    cache: Arc<C>,
    name: Arc<str>,
    key_fn: F,
    duration: Histogram<f64>,
    _phantom: PhantomData<fn(Req) -> Res>,
}

impl<C, F, Req, Res> RedisCacheLayer<C, F, Req, Res> {
    /// Creates a new `RedisCacheLayer` with the given cache backend, key extractor, and name.
    ///
    /// `name` is reported as the `cache.name` attribute on all telemetry emitted by this layer.
    pub fn new(cache: C, key_fn: F, name: impl Into<String>) -> Self {
        let duration =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .f64_histogram(LOOKUP_DURATION)
                .with_unit("s")
                .build();
        Self {
            cache: Arc::new(cache),
            name: Arc::from(name.into().as_str()),
            key_fn,
            duration,
            _phantom: PhantomData,
        }
    }
}

impl<C, F, Req, Res> Clone for RedisCacheLayer<C, F, Req, Res>
where
    F: Clone,
{
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            duration: self.duration.clone(),
            _phantom: PhantomData,
        }
    }
}

impl<S, C, F, Req, Res> Layer<S> for RedisCacheLayer<C, F, Req, Res>
where
    C: Cache,
    F: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
    Req: Send + 'static,
    Res: Serialize + DeserializeOwned + Send + 'static,
{
    type Service = RedisCacheService<C, F, S, Req, Res>;

    fn layer(&self, inner: S) -> Self::Service {
        RedisCacheService {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            duration: self.duration.clone(),
            inner,
            _phantom: PhantomData,
        }
    }
}

/// Tower [`Service`] produced by [`RedisCacheLayer`].
pub struct RedisCacheService<C, F, S, Req, Res> {
    cache: Arc<C>,
    name: Arc<str>,
    key_fn: F,
    duration: Histogram<f64>,
    inner: S,
    _phantom: PhantomData<fn(Req) -> Res>,
}

impl<C, F, S, Req, Res> Clone for RedisCacheService<C, F, S, Req, Res>
where
    F: Clone,
    S: Clone,
{
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            duration: self.duration.clone(),
            inner: self.inner.clone(),
            _phantom: PhantomData,
        }
    }
}

impl<C, F, S, Req, Res> Service<Req> for RedisCacheService<C, F, S, Req, Res>
where
    C: Cache,
    F: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
    S: Service<Req, Response = Res> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    Req: Send + 'static,
    Res: Serialize + DeserializeOwned + Send + 'static,
{
    type Response = Res;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Res, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let key = (self.key_fn)(&req);
        let cache = Arc::clone(&self.cache);
        let name = Arc::clone(&self.name);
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
                "cache.name" = &*name,
                async {
                    let mut timer = duration.record_duration_on_drop([
                        KeyValue::new("cache.type", CACHE_TYPE),
                        KeyValue::new("cache.name", name.to_string()),
                    ]);
                    // Backend errors and deserialization errors both fall through to the inner service.
                    if let Ok(Some(bytes)) = cache.get(&key).await
                        && let Ok(value) = serde_json::from_slice::<Res>(&bytes)
                    {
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

            let response = inner.call(req).await?;
            if let Ok(bytes) = serde_json::to_vec(&response) {
                // Ignore write errors — the response is still returned to the caller.
                let _ = cache.set(&key, bytes).await;
            }
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::convert::Infallible;
    use std::sync::Mutex;

    use tower::{ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::Error;
    use crate::key_extractors::serialize_sha3;

    /// HashMap-backed [`Cache`] for testing.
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

    /// [`Cache`] that always fails, for exercising the error-treated-as-miss path.
    struct FailingCache;

    impl Cache for FailingCache {
        async fn get(&self, _key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
            Err(Error::Backend {
                source: "boom".into(),
            })
        }

        async fn set(&self, _key: &[u8], _value: Vec<u8>) -> Result<(), Error> {
            Err(Error::Backend {
                source: "boom".into(),
            })
        }
    }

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
        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                FakeCache::new(),
                serialize_sha3,
                "test",
            ))
            .service(inner.clone());

        let response = svc.ready().await.unwrap().call(42u32).await.unwrap();
        assert_eq!(response, "42");
        assert_eq!(inner.call_count(), 1);

        // Second call with the same request must hit the cache.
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
            .layer(RedisCacheLayer::new(
                FakeCache::new(),
                serialize_sha3,
                "test",
            ))
            .service(inner.clone());

        svc.ready().await.unwrap().call(1u32).await.unwrap();
        svc.ready().await.unwrap().call(2u32).await.unwrap();
        assert_eq!(
            inner.call_count(),
            2,
            "cache misses: inner should have been called once per unique request"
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
        let svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                FakeCache::new(),
                serialize_sha3,
                "test",
            ))
            .service(inner.clone());

        svc.clone().oneshot(99u32).await.unwrap();
        svc.clone().oneshot(99u32).await.unwrap();

        assert_eq!(
            inner.call_count(),
            1,
            "cloned services share the same cache"
        );
    }

    #[tokio::test]
    async fn cache_backend_error_treated_as_miss() {
        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(FailingCache, serialize_sha3, "test"))
            .service(inner.clone());

        // Both calls hit the inner service because the cache always errors, but the
        // caller still sees the inner service's response — the error does not surface.
        let a = svc.ready().await.unwrap().call(1u32).await.unwrap();
        let b = svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_eq!(a, "1");
        assert_eq!(b, "1");
        assert_eq!(
            inner.call_count(),
            2,
            "cache errors must fall through to the inner service"
        );
    }

    #[tokio::test]
    async fn lookup_records_miss_then_hit_telemetry() {
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                FakeCache::new(),
                serialize_sha3,
                "my_cache",
            ))
            .service(CountingService::new());

        // First call misses.
        svc.ready().await.unwrap().call(1u32).await.unwrap();
        // Second call hits.
        svc.ready().await.unwrap().call(1u32).await.unwrap();

        assert_span!(
            ctx,
            "apollo.platform.cache.lookup",
            "cache.type" = "redis",
            "cache.name" = "my_cache",
            "cache.status" = "miss",
        );
        assert_span!(
            ctx,
            "apollo.platform.cache.lookup",
            "cache.type" = "redis",
            "cache.name" = "my_cache",
            "cache.status" = "hit",
        );
        assert_metric!(
            ctx,
            "apollo.platform.cache.lookup.duration",
            count: 1,
            "cache.type" = "redis",
            "cache.name" = "my_cache",
            "cache.status" = "miss",
        );
        assert_metric!(
            ctx,
            "apollo.platform.cache.lookup.duration",
            count: 1,
            "cache.type" = "redis",
            "cache.name" = "my_cache",
            "cache.status" = "hit",
        );
    }
}
