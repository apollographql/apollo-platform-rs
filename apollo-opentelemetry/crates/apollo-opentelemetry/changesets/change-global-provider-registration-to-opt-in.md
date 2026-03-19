---
type: fix!
description: change global provider registration to opt
---

Previously, `TelemetryBuilder` registered tracer and meter providers globally by default.
This is now opt-in: call `with_global_tracer_provider()` and/or `with_global_meter_provider()`
to enable global registration.

Migration: If you rely on `opentelemetry::global::tracer()` or `opentelemetry::global::meter()`,
add the corresponding builder calls:

```rust
Telemetry::builder(config)
    .with_global_tracer_provider()
    .with_global_meter_provider()
    .build()
```
