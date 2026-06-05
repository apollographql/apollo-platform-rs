# Integration Guide

## Building the probe service

Use `HealthEndpoints::builder` to configure and assemble the probe service. Pass a
`HealthEndpointsConfig`, register indicators, and call `into_service` to get a tower
`Service`.

### Basic usage

If your router accepts a tower `Service` directly, chain `.build().into_service()` and
pass the result. `HealthService` handles its own path dispatch and returns `404 Not Found`
for any path not matching a configured probe endpoint.

```rust,no_run
use apollo_healthcheck::{HealthEndpoints, LivenessSignal, ReadinessSignal, StartupLatch};
use apollo_healthcheck::config::HealthEndpointsConfig;

let (_signal, readiness) = ReadinessSignal::pair("backpressure");
let (_signal, liveness)  = LivenessSignal::pair("process");
let (_latch,  startup)   = StartupLatch::pair("init");

let health_svc = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(readiness)
    .liveness(liveness)
    .startup(startup)
    .build()
    .into_service();
```

### Advanced: registering with an axum Router

When you need to register each probe as a distinct route in an axum `Router`, or hand
the paths to Kubernetes probe config, capture them before `into_service` consumes `self`:

```rust,no_run
use apollo_healthcheck::{HealthEndpoints, LivenessSignal, ReadinessSignal, StartupLatch};
use apollo_healthcheck::config::HealthEndpointsConfig;

let (_signal, readiness) = ReadinessSignal::pair("backpressure");
let (_signal, liveness)  = LivenessSignal::pair("process");
let (_latch,  startup)   = StartupLatch::pair("init");

let endpoints = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(readiness)
    .liveness(liveness)
    .startup(startup)
    .build();

// Capture paths before into_service consumes self.
let live_path    = endpoints.liveness_path().to_string();
let ready_path   = endpoints.readiness_path().to_string();
let startup_path = endpoints.startup_path().to_string();
let health_svc   = endpoints.into_service();

let app = axum::Router::new()
    .route_service(&live_path,    health_svc.clone())
    .route_service(&ready_path,   health_svc.clone())
    .route_service(&startup_path, health_svc);
```

## Configuration

`HealthEndpointsConfig` controls the readiness recovery TTL and the URL paths for all
three probe endpoints. Every field has a default, so you only need to supply values you
want to change. Parse from YAML using `apollo_configuration::parse_yaml`:

```rust,no_run
use apollo_healthcheck::config::HealthEndpointsConfig;

let yaml = "recovery_ttl: 60s";
let config: HealthEndpointsConfig =
    apollo_configuration::parse_yaml(yaml, &Default::default()).unwrap();
```

### recovery_ttl

**Default:** `30s`

TTL for readiness indicators. Accepts human-readable durations: `30s`, `5m`, `1h30m`.
After `report_unhealthy` is called the indicator stays unhealthy for this duration; each
subsequent `report_unhealthy` call resets the window. The builder applies this value
automatically when `.readiness(indicator)` is called — create signals with
`ReadinessSignal::pair` and the TTL is wired up for you. A shorter TTL recovers traffic
faster; a longer TTL gives transient conditions more time to resolve before traffic
resumes.

### paths.liveness

**Default:** `/health/live`

URL path for the liveness probe. Returns `200 OK` when all registered liveness
indicators are healthy, `503 Service Unavailable` otherwise.

### paths.readiness

**Default:** `/health/ready`

URL path for the readiness probe. Returns `200 OK` when all registered readiness
indicators are healthy, `503 Service Unavailable` otherwise.

### paths.startup

**Default:** `/health/startup`

URL path for the startup probe. Returns `503 Service Unavailable` while any registered
startup indicator is pending, `200 OK` once all have fired.

## Wiring HealthReporterLayer

`HealthReporterLayer` is a tower middleware that watches responses from your service
and drives a `ReadinessSignal` automatically. Add it to your service stack rather than
wiring signal calls by hand.

```rust,no_run
use apollo_healthcheck::{HealthClassification, HealthEndpoints, HealthReporterLayer, ReadinessSignal};
use apollo_healthcheck::config::HealthEndpointsConfig;
use tower::ServiceBuilder;

let my_service = tower::service_fn(|_: http::Request<()>| async {
    Ok::<_, String>(http::Response::new(()))
});

let (signal, indicator) = ReadinessSignal::pair("backpressure");

let _service = ServiceBuilder::new()
    .layer(HealthReporterLayer::new(signal, |res: &http::Response<()>| {
        if res.status() == 503 {
            HealthClassification::Unhealthy("overloaded")
        } else {
            HealthClassification::Healthy
        }
    }))
    .service(my_service);

// Register the indicator so the probe endpoint reflects the layer-driven state.
let _health = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(indicator)
    .build()
    .into_service();
```

When `my_service` returns an error, the signal is always marked unhealthy
regardless of the classifier.

## Using classifiers

The `classifiers` module provides ready-made classifiers for common scenarios.

| Classifier | Scenario |
|-----------|---------|
| `classifiers::http_server_errors()` | Mark unhealthy on any 5xx response. Recovers automatically via the readiness TTL. |
| `classifiers::errors_only()` | Mark unhealthy only on tower `Err` results. Treats all HTTP responses as healthy. |

```rust,no_run
use apollo_healthcheck::{HealthEndpoints, HealthReporterLayer, ReadinessSignal, classifiers};
use apollo_healthcheck::config::HealthEndpointsConfig;

let (signal, indicator) = ReadinessSignal::pair("backpressure");
let _layer = HealthReporterLayer::new(signal, classifiers::http_server_errors());

let _health = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(indicator)
    .build()
    .into_service();

// When your service returns a 5xx response, the layer marks the signal unhealthy.
// GET /health/ready → HTTP 503
// {"status":"unhealthy","indicators":{"backpressure":{"status":"unhealthy","reason":"...","since":"2026-04-22T14:01:00Z"}}}
//
// After the recovery_ttl elapses with no further 5xx responses:
// GET /health/ready → HTTP 200
// {"status":"healthy","indicators":{"backpressure":{"status":"healthy"}}}
```

Use a closure when the built-in classifiers don't match your scenario.
