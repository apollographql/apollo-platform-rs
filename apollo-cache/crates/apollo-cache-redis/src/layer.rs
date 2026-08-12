use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use apollo_opentelemetry::metrics::HistogramExt as _;
use apollo_opentelemetry::{default_instrumentation_scope, span, span_attr};
use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use tower::{Layer, Service};

use crate::Cache;

const CACHE_TYPE: &str = "redis";
const LOOKUP_SPAN: &str = "apollo.platform.cache.lookup";
const LOOKUP_DURATION: &str = "apollo.platform.cache.lookup.duration";

/// Tower [`Layer`] that wraps a service with a Redis-backed cache.
///
/// Requests are converted to cache keys by `key_fn`. Cache hits are decoded and returned
/// without calling the inner service. Misses (or backend errors) fall through to the inner
/// service and its response is encoded and written back into the cache.
///
/// Every lookup emits an `apollo.platform.cache.lookup` span and records to the
/// `apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=redis`,
/// `cache.name`, and `cache.status=hit|miss`.
pub struct RedisCacheLayer<C, K, E, D, Req, Res> {
    cache: Arc<C>,
    name: Arc<str>,
    key_fn: K,
    encode_fn: E,
    decode_fn: D,
    duration: Histogram<f64>,
    _phantom: PhantomData<fn(Req) -> Res>,
}

impl<C, K, E, D, Req, Res> RedisCacheLayer<C, K, E, D, Req, Res> {
    /// Creates a new `RedisCacheLayer` with the given cache backend, key extractor,
    /// value encoder, value decoder, and name.
    ///
    /// `name` is reported as the `cache.name` attribute on all telemetry emitted by this layer.
    pub fn new(cache: C, key_fn: K, encode_fn: E, decode_fn: D, name: impl Into<String>) -> Self {
        let duration =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
                .f64_histogram(LOOKUP_DURATION)
                .with_unit("s")
                .build();
        Self {
            cache: Arc::new(cache),
            name: Arc::from(name.into().as_str()),
            key_fn,
            encode_fn,
            decode_fn,
            duration,
            _phantom: PhantomData,
        }
    }
}

impl<C, K, E, D, Req, Res> Clone for RedisCacheLayer<C, K, E, D, Req, Res>
where
    K: Clone,
    E: Clone,
    D: Clone,
{
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            encode_fn: self.encode_fn.clone(),
            decode_fn: self.decode_fn.clone(),
            duration: self.duration.clone(),
            _phantom: PhantomData,
        }
    }
}

impl<S, C, K, E, D, Req, Res> Layer<S> for RedisCacheLayer<C, K, E, D, Req, Res>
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
    type Service = RedisCacheService<C, K, E, D, S, Req, Res>;

    fn layer(&self, inner: S) -> Self::Service {
        RedisCacheService {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            encode_fn: self.encode_fn.clone(),
            decode_fn: self.decode_fn.clone(),
            duration: self.duration.clone(),
            inner,
            _phantom: PhantomData,
        }
    }
}

/// Tower [`Service`] produced by [`RedisCacheLayer`].
pub struct RedisCacheService<C, K, E, D, S, Req, Res> {
    cache: Arc<C>,
    name: Arc<str>,
    key_fn: K,
    encode_fn: E,
    decode_fn: D,
    duration: Histogram<f64>,
    inner: S,
    _phantom: PhantomData<fn(Req) -> Res>,
}

impl<C, K, E, D, S, Req, Res> Clone for RedisCacheService<C, K, E, D, S, Req, Res>
where
    K: Clone,
    E: Clone,
    D: Clone,
    S: Clone,
{
    fn clone(&self) -> Self {
        Self {
            cache: Arc::clone(&self.cache),
            name: Arc::clone(&self.name),
            key_fn: self.key_fn.clone(),
            encode_fn: self.encode_fn.clone(),
            decode_fn: self.decode_fn.clone(),
            duration: self.duration.clone(),
            inner: self.inner.clone(),
            _phantom: PhantomData,
        }
    }
}

impl<C, K, E, D, S, Req, Res> Service<Req> for RedisCacheService<C, K, E, D, S, Req, Res>
where
    C: Cache,
    K: Fn(&Req) -> Vec<u8> + Clone + Send + Sync + 'static,
    E: Fn(&Res) -> Vec<u8> + Clone + Send + Sync + 'static,
    D: Fn(&[u8]) -> Result<Res, Box<dyn std::error::Error + Send + Sync>>
        + Clone
        + Send
        + Sync
        + 'static,
    S: Service<Req, Response = Res> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    Req: Send + 'static,
    Res: Send + 'static,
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
        let encode_fn = self.encode_fn.clone();
        let decode_fn = self.decode_fn.clone();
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
                    // Backend errors and decode errors both fall through to the inner service.
                    if let Ok(Some(bytes)) = cache.get(&key).await
                        && let Ok(value) = decode_fn(&bytes)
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
            let bytes = encode_fn(&response);
            // Ignore write errors — the response is still returned to the caller.
            let _ = cache.set(&key, bytes).await;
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
    use crate::value_encoders::{json_decode, json_encode};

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

        fn with_entry(key: Vec<u8>, value: Vec<u8>) -> Self {
            let cache = Self::new();
            cache.store.lock().unwrap().insert(key, value);
            cache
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
                json_encode,
                json_decode,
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
                json_encode,
                json_decode,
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
                json_encode,
                json_decode,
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
        use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};

        let ctx = TelemetryContext::new();

        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                FailingCache,
                serialize_sha3,
                json_encode,
                json_decode,
                "test",
            ))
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

        // A backend error records cache.status = "miss", same as a genuine Ok(None).
        assert_span!(
            ctx,
            "apollo.platform.cache.lookup",
            "cache.type" = "redis",
            "cache.name" = "test",
            "cache.status" = "miss",
        );
        assert_metric!(
            ctx,
            "apollo.platform.cache.lookup.duration",
            count: 2,
            "cache.type" = "redis",
            "cache.name" = "test",
            "cache.status" = "miss",
        );
    }

    #[tokio::test]
    async fn key_extractor_bounds_not_imposed_by_layer() {
        // A request type with no Serialize impl — bounds come from the extractor, not the layer.
        struct RawRequest {
            id: u32,
            // Intentionally excluded from the key to show the extractor controls cache identity.
            _extra: String,
        }

        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                FakeCache::new(),
                // Custom extractor: only the id is part of the key.
                |req: &RawRequest| req.id.to_le_bytes().to_vec(),
                json_encode::<String>,
                json_decode::<String>,
                "test",
            ))
            .service(tower::service_fn({
                let calls = inner.calls.clone();
                move |req: RawRequest| {
                    *calls.lock().unwrap() += 1;
                    std::future::ready(Ok::<String, Infallible>(req.id.to_string()))
                }
            }));

        // First call: miss.
        let r1 = svc
            .ready()
            .await
            .unwrap()
            .call(RawRequest {
                id: 7,
                _extra: "a".into(),
            })
            .await
            .unwrap();
        assert_eq!(r1, "7");
        assert_eq!(inner.call_count(), 1);

        // Second call: same id, different extra — hits because only id is keyed.
        let r2 = svc
            .ready()
            .await
            .unwrap()
            .call(RawRequest {
                id: 7,
                _extra: "b".into(),
            })
            .await
            .unwrap();
        assert_eq!(r2, "7");
        assert_eq!(inner.call_count(), 1, "cache hit — inner not called again");
    }

    #[tokio::test]
    async fn decode_failure_falls_through_to_inner_service() {
        // Pre-seed the cache with bytes that cannot be decoded as String.
        let key = serialize_sha3(&1u32);
        let cache = FakeCache::with_entry(key, b"not valid json".to_vec());

        let inner = CountingService::new();
        let mut svc = ServiceBuilder::new()
            .layer(RedisCacheLayer::new(
                cache,
                serialize_sha3,
                json_encode,
                json_decode,
                "test",
            ))
            .service(inner.clone());

        // The bad bytes cause a decode error, which is treated as a miss.
        let response = svc.ready().await.unwrap().call(1u32).await.unwrap();
        assert_eq!(response, "1");
        assert_eq!(
            inner.call_count(),
            1,
            "decode failure must fall through to inner service"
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
                json_encode,
                json_decode,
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
