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

### Configuration

`HealthEndpointsConfig` controls the readiness recovery TTL and the URL paths for the
three probe endpoints. See the [Configuration Reference](./configuration.md) for all
fields and their defaults.

## HealthReporterLayer

`HealthReporterLayer` is a tower middleware that watches responses from your service
and drives a `ReadinessSignal` automatically. Add it to your service stack rather than
wiring signal calls by hand.

```mermaid
sequenceDiagram
    participant Client
    participant HealthReporterLayer
    participant InnerService
    participant ReadinessSignal

    Client->>HealthReporterLayer: request
    HealthReporterLayer->>InnerService: request (pass-through)
    InnerService-->>HealthReporterLayer: response
    HealthReporterLayer->>HealthReporterLayer: classifier(response)
    alt Unhealthy
        HealthReporterLayer->>ReadinessSignal: report_unhealthy(reason)
    end
    HealthReporterLayer-->>Client: response (unchanged)
```

When the inner service returns an error, the signal is always marked unhealthy
regardless of the classifier.

### Basic usage

The `classifiers` module provides ready-made classifiers for the most common scenarios:

| Classifier | Scenario |
|-----------|---------|
| `classifiers::http_server_errors()` | Mark unhealthy on any 5xx response. Recovers automatically via the readiness TTL. |
| `classifiers::errors_only()` | Mark unhealthy only on tower `Err` results. Treats all HTTP responses as healthy. |

```rust,no_run
use apollo_healthcheck::{HealthEndpoints, HealthReporterLayer, ReadinessSignal, classifiers};
use apollo_healthcheck::config::HealthEndpointsConfig;

let my_service = tower::service_fn(|_: http::Request<()>| async {
    Ok::<_, String>(http::Response::new(()))
});

let (signal, indicator) = ReadinessSignal::pair("backpressure");

let _service = tower::ServiceBuilder::new()
    .layer(HealthReporterLayer::new(signal, classifiers::http_server_errors()))
    .service(my_service);

// Register the indicator so the probe endpoint reflects the layer-driven state.
let _health = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(indicator)
    .build()
    .into_service();

```

When your service returns a 5xx response, the layer marks the signal unhealthy:

```
GET /health/ready → HTTP 503
```
```json
{
  "status": "unhealthy",
  "indicators": {
    "backpressure": {
      "status": "unhealthy",
      "reason": "HTTP 503 Service Unavailable",
      "since": "2026-04-22T14:01:00Z"
    }
  }
}
```

After the `recovery_ttl` elapses with no further 5xx responses:

```
GET /health/ready → HTTP 200
```
```json
{
  "status": "healthy",
  "indicators": {
    "backpressure": { "status": "healthy" }
  }
}
```

### Advanced: custom classifier

Use a closure when the built-in classifiers don't match your scenario:

```rust,no_run
use apollo_healthcheck::{HealthClassification, HealthReporterLayer, ReadinessSignal};

let (signal, _indicator) = ReadinessSignal::pair("backpressure");

let _layer = HealthReporterLayer::new(signal, |res: &http::Response<()>| {
    if res.status() == 503 {
        HealthClassification::Unhealthy("overloaded")
    } else {
        HealthClassification::Healthy
    }
});
```
