---
type: feat
description: add PollGuard/GaugeExt::poll for periodic gauge reporting
---

Adds `GaugeExt::poll`, a fifth RAII guard in `metrics` for state that must be
sampled periodically rather than recorded at a single point in time (cache
entry counts, connection pool sizes, and similar). It spawns a background
task that calls a callback on a fixed interval, passing a `GaugeObserver` the
callback can use to report one or more attribute combinations per tick:

```rust
use std::time::Duration;
use apollo_opentelemetry::metrics::GaugeExt;

let _guard = meter
    .i64_gauge("apollo.router.cache.size")
    .build()
    .poll(Duration::from_secs(5), move |observer| {
        observer.observe(memory_count.load(Ordering::Relaxed), &[KeyValue::new("type", "memory")]);
        observer.observe(redis_count.load(Ordering::Relaxed), &[KeyValue::new("type", "redis")]);
    });
```

Unlike `ObservableGauge`, sampling happens on a plain synchronous `Gauge` on
your own schedule, rather than whenever the SDK's collection cycle runs.
Dropping the returned `PollGuard` cancels the background task; call
`PollGuard::shutdown().await` instead when the caller needs a guarantee that
no further callback invocations will occur once it returns.
