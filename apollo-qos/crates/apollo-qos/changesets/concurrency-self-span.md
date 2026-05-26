---
type: feat
description: ConcurrencyLimitLayer emits its own apollo.qos.concurrency_limit span
---

`ConcurrencyLimitLayer` now opens an `apollo.qos.concurrency_limit` span per
request, carrying an `apollo.qos.concurrency_limit.name` attribute set to
the service instance name supplied at construction.

The span is self-contained — no outer telemetry layer is required for it
to appear in traces, and a request that is never polled emits no span.
