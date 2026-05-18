---
type: feat
description: RateLimitLayer emits its own apollo.qos.rate_limit span
---

`RateLimitLayer` now opens an `apollo.qos.rate_limit` span per request,
carrying an `apollo.qos.rate_limit.name` attribute set to the service
instance name supplied at construction.

The span is self-contained — no outer telemetry layer is required for it
to appear in traces, and a request that is never polled emits no span.
