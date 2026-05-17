---
type: feat
description: add HealthEndpoints builder and axum probe router
---

Introduces `HealthEndpoints` and `HealthEndpointsBuilder`, the public mounting API for the health probe service. Build with `HealthEndpoints::builder(config)`, register indicators, then mount with `into_router()` to get an `axum::Router` with all three probe endpoints pre-wired.
