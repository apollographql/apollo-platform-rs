//! Cost per request of three things to put beneath layers that clone their inner service on
//! every call, over a stack that is expensive to clone: nothing (every clone copies the stack),
//! a `tower::buffer::Buffer`, and the pool, with and without a metrics SDK installed.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;
use std::time::Instant;

use apollo_service_pool::PooledLayer;
use apollo_service_pool::ServicePoolConfig;
use criterion::BenchmarkId;
use criterion::Criterion;
use criterion::criterion_group;
use criterion::criterion_main;
use opentelemetry_sdk::metrics::ManualReader;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use tower::Layer as _;
use tower::Service;
use tower::ServiceExt as _;
use tower::buffer::BufferLayer;
use tower::util::BoxCloneService;

#[derive(Clone)]
struct Endpoint {
    _state: [Arc<()>; 20],
}

impl Service<u64> for Endpoint {
    type Response = u64;
    type Error = Infallible;
    type Future = std::future::Ready<Result<u64, Infallible>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: u64) -> Self::Future {
        std::future::ready(Ok(request))
    }
}

/// Moves its ready service into the response future and leaves a clone behind, as many tower
/// layers do.
#[derive(Clone)]
struct CloneOnCall<S>(S);

impl<S> Service<u64> for CloneOnCall<S>
where
    S: Service<u64> + Clone + Send + 'static,
    S::Future: Send,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.0.poll_ready(cx)
    }

    fn call(&mut self, request: u64) -> Self::Future {
        let clone = self.0.clone();
        let mut ready = std::mem::replace(&mut self.0, clone);
        Box::pin(async move { ready.call(request).await })
    }
}

/// Forwards every request without cloning, as most layers of a middleware stack do.
#[derive(Clone)]
struct PassThrough<S>(S);

impl<S: Service<u64>> Service<u64> for PassThrough<S> {
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.0.poll_ready(cx)
    }

    fn call(&mut self, request: u64) -> Self::Future {
        self.0.call(request)
    }
}

/// Twenty boxed layers over an endpoint holding twenty `Arc`s, so one clone makes twenty
/// allocations, as cloning a type-erased middleware stack does.
fn expensive_stack() -> BoxCloneService<u64, u64, Infallible> {
    let endpoint = Endpoint {
        _state: std::array::from_fn(|_| Arc::new(())),
    };
    (0..20).fold(BoxCloneService::new(endpoint), |inner, _| {
        BoxCloneService::new(PassThrough(inner))
    })
}

fn cloning_layers<S>(inner: S) -> BoxCloneService<u64, u64, S::Error>
where
    S: Service<u64, Response = u64> + Clone + Send + 'static,
    S::Future: Send,
    S::Error: 'static,
{
    BoxCloneService::new(CloneOnCall(CloneOnCall(CloneOnCall(inner))))
}

/// Sends `requests` requests split across `tasks` concurrent tasks, each request through its own
/// clone of `service`, and returns the wall time they took.
fn run<S>(runtime: &tokio::runtime::Runtime, service: &S, tasks: u64, requests: u64) -> Duration
where
    S: Service<u64> + Clone + Send + 'static,
    S::Future: Send,
    S::Error: std::fmt::Debug,
{
    let per_task = requests.div_ceil(tasks);
    runtime.block_on(async {
        let started = Instant::now();
        let handles: Vec<_> = (0..tasks)
            .map(|_| {
                let service = service.clone();
                tokio::spawn(async move {
                    for request in 0..per_task {
                        service.clone().oneshot(request).await.unwrap();
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.await.unwrap();
        }
        started.elapsed()
    })
}

fn sharing(c: &mut Criterion) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .build()
        .unwrap();
    let pool = || PooledLayer::new("bench", &ServicePoolConfig::default());
    let cloned = cloning_layers(expensive_stack());
    let buffered =
        runtime.block_on(async { cloning_layers(BufferLayer::new(1024).layer(expensive_stack())) });
    let pooled = cloning_layers(pool().layer(expensive_stack()));
    // Instruments bind to the provider installed when the pool is built, so only this pool pays
    // for recording metrics.
    opentelemetry::global::set_meter_provider(
        SdkMeterProvider::builder()
            .with_reader(ManualReader::builder().build())
            .build(),
    );
    let pooled_with_metrics = cloning_layers(pool().layer(expensive_stack()));

    let mut group = c.benchmark_group("request");
    for tasks in [1, 4] {
        group.bench_with_input(BenchmarkId::new("clone", tasks), &tasks, |b, &tasks| {
            b.iter_custom(|requests| run(&runtime, &cloned, tasks, requests));
        });
        group.bench_with_input(BenchmarkId::new("buffer", tasks), &tasks, |b, &tasks| {
            b.iter_custom(|requests| run(&runtime, &buffered, tasks, requests));
        });
        group.bench_with_input(BenchmarkId::new("pool", tasks), &tasks, |b, &tasks| {
            b.iter_custom(|requests| run(&runtime, &pooled, tasks, requests));
        });
        group.bench_with_input(
            BenchmarkId::new("pool_with_metrics", tasks),
            &tasks,
            |b, &tasks| {
                b.iter_custom(|requests| run(&runtime, &pooled_with_metrics, tasks, requests));
            },
        );
    }
    group.finish();
}

criterion_group!(benches, sharing);
criterion_main!(benches);
