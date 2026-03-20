---
type: fix!
description: change global provider registration to opt
---

Previously, `TelemetryBuilder` registered tracer and meter providers globally by default.
This is now opt-in: call `with_global_tracer_provider()` and/or `with_global_meter_provider()`
to enable global registration.

A new `with_globals()` convenience method enables all global registrations at once (tracer
provider, meter provider, log bridge, tracing bridge, and propagator).

Migration: If you previously relied on global registration, use `with_globals()` or call the
individual methods as needed:

```rust
// Enable everything globally
Telemetry::builder(config)
    .with_globals()
    .build()

// Or opt in selectively
Telemetry::builder(config)
    .with_global_tracer_provider()
    .with_global_meter_provider()
    .build()
```
