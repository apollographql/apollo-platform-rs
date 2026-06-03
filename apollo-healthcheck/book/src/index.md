# apollo-healthcheck

Standard liveness, readiness, and startup probe endpoints for tower-based services.

## What It Does

`apollo-healthcheck` gives services a consistent way to expose health probe endpoints.
Application layers signal health state changes through write handles. The crate
aggregates those signals and responds to probe requests accordingly. The builder
configures which endpoints to expose and their named indicators and returns a tower
`Service` ready to mount alongside the application.

```rust,no_run
use apollo_healthcheck::{
    HealthClassification, HealthEndpoints, HealthReporterLayer,
    LivenessSignal, ReadinessSignal, StartupLatch,
};
use apollo_healthcheck::config::HealthEndpointsConfig;
use tower::ServiceBuilder;

let (backpressure, bp_indicator) = ReadinessSignal::pair("backpressure");
let (_process, lv_indicator)     = LivenessSignal::pair("process");
let (_init, st_indicator)        = StartupLatch::pair("init");

let my_service = tower::service_fn(|_: http::Request<()>| async {
    Ok::<_, String>(http::Response::new(()))
});

let _service = ServiceBuilder::new()
    .layer(HealthReporterLayer::new(backpressure, |res: &http::Response<()>| {
        if res.status() == 503 {
            HealthClassification::Unhealthy("overloaded")
        } else {
            HealthClassification::Healthy
        }
    }))
    .service(my_service);

let _health = HealthEndpoints::builder(HealthEndpointsConfig::default())
    .readiness(bp_indicator)
    .liveness(lv_indicator)
    .startup(st_indicator)
    .build()
    .into_service();
```

## Learn More

- **[Probe Model](./probe-model.md)** — Signal pairs, the three probe types, and when to use each
- **[Integration Guide](./integration.md)** — Building the service, wiring `HealthReporterLayer`, and configuration
- **[Observability Reference](./observability.md)** — Metrics, structured logs, and response body format
