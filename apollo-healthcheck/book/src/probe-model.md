# Probe Model

## Signal pairs

Each indicator has two sides: a write handle (signal or latch) held by the application
and a read-side indicator registered with the probe service. The probe service reads
from the indicator on every request. Application code reports health state through
the write handle.

```
  Application              Probe service
  ──────────               ─────────────
  ReadinessSignal          ReadinessIndicator
  LivenessSignal           LivenessIndicator
  StartupLatch             StartupIndicator
```

## The three probe types

- [Liveness](#liveness): a liveness failure means the process should be restarted.
- [Readiness](#readiness): a readiness failure means the process is still working, but can't accept new traffic. For example, if a database connection is broken or if a request concurrency limit is breached.
- [Startup](#startup): indicates the process cannot accept requests until the startup latch is triggered for the first time.

### Liveness

A liveness failure signals to the orchestrator that the process should be restarted. Use
it for conditions where the process is still running but can no longer make progress —
deadlocks or hung threads that prevent a clean self-exit. There is no automatic recovery;
the indicator stays unhealthy until `set_healthy` is called explicitly.

```rust,no_run
use apollo_healthcheck::LivenessSignal;

let (signal, _indicator) = LivenessSignal::pair("process");

signal.set_unhealthy("deadlock detected");
// GET /health/live → HTTP 503
// {"status":"unhealthy","indicators":{"process":{"status":"unhealthy","reason":"deadlock detected","since":"2026-04-22T14:01:00Z"}}}

signal.set_healthy();
// GET /health/live → HTTP 200
// {"status":"healthy","indicators":{"process":{"status":"healthy"}}}
```

### Readiness

A readiness failure means the process is alive but should not receive new traffic,
for example, it is under backpressure or a dependency is degraded.

The indicator auto-recovers after the TTL elapses with no further `report_unhealthy`
call. Each `report_unhealthy` call resets the window. Call `clear` to recover
immediately without waiting.

```mermaid
stateDiagram-v2
    [*] --> Healthy
    Healthy --> Unhealthy : report_unhealthy(reason)
    Unhealthy --> Unhealthy : report_unhealthy(reason)\n(resets TTL window)
    Unhealthy --> Healthy : TTL elapsed with no further signal
    Unhealthy --> Healthy : clear()
```

```rust,no_run
use apollo_healthcheck::ReadinessSignal;

let (signal, _indicator) = ReadinessSignal::pair("backpressure");

signal.report_unhealthy("queue depth exceeded");
// GET /health/ready → HTTP 503
// {"status":"unhealthy","indicators":{"backpressure":{"status":"unhealthy","reason":"queue depth exceeded","since":"2026-04-22T14:01:00Z"}}}

// Recovers automatically after the TTL, or immediately via clear:
signal.clear();
// GET /health/ready → HTTP 200
// {"status":"healthy","indicators":{"backpressure":{"status":"healthy"}}}
```

#### Choosing a TTL
Set [`recovery_ttl`](./integration.md#recovery_ttl) in your config and create signals
with `ReadinessSignal::pair` — the builder applies the TTL automatically. A shorter TTL
recovers traffic faster; a longer TTL gives transient conditions more time to resolve
before traffic resumes. Set it based on how long your slowest upstream takes to recover
in practice.

### Startup

The indicator starts as `Pending` and transitions permanently to `Healthy` the first time
`mark_started` is called. The probe endpoint returns `503` while the indicator is pending.

```rust,no_run
use apollo_healthcheck::StartupLatch;

let (latch, _indicator) = StartupLatch::pair("init");
// GET /health/startup → HTTP 503
// {"status":"unhealthy","indicators":{"init":{"status":"pending"}}}

latch.mark_started();
// GET /health/startup → HTTP 200
// {"status":"healthy","indicators":{"init":{"status":"healthy"}}}
```

## Multiple indicators per probe

The builder accepts multiple indicators per probe type. All registered indicators
must be healthy for the probe endpoint to return `200 OK`. This lets separate
application layers each own a named indicator for the same probe without sharing
state.

```rust,no_run
use apollo_healthcheck::{HealthEndpoints, ReadinessSignal};
use apollo_healthcheck::config::HealthEndpointsConfig;

let (_s1, upstream) = ReadinessSignal::pair("upstream");
let (_s2, backpressure) = ReadinessSignal::pair("backpressure");

let _service = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(upstream)
    .readiness(backpressure)
    .build()
    .into_service();
```
