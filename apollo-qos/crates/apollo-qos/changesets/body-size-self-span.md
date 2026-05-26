---
type: feat
description: BodySizeLimitLayer emits its own apollo.qos.body_size_limit span
---

`BodySizeLimitLayer` now opens an `apollo.qos.body_size_limit` span per
request, carrying an `apollo.qos.body_size_limit.name` attribute set to the
service instance name supplied at construction. On rejection the span
additionally records `apollo.qos.body_size_limit.exceeded = true`, so
operators can filter rejection traces in tools that don't surface
metric-side labels.

The span is self-contained — no outer telemetry layer is required for the
attributes to land, and a request that is never polled emits no span.
