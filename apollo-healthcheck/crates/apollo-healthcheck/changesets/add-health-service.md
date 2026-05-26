---
type: feat
description: add HealthEndpoints builder and tower probe service
---

Introduces `HealthEndpoints`, `HealthEndpointsBuilder`, and `HealthService`.

Build with `HealthEndpoints::builder(config)`, register indicators with `.liveness()`, `.readiness()`, and `.startup()`, then call `.into_service()` to get a `tower::Service` that handles the three probe endpoints:

```rust
let service = HealthEndpoints::builder(config)
    .readiness(bp_indicator)
    .liveness(lv_indicator)
    .startup(st_indicator)
    .build()
    .into_service();
```
