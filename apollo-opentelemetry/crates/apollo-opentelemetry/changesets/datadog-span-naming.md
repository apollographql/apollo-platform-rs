---
type: feat
description: add Datadog span naming processor
---

`DatadogSpanRenamingProcessor` derives `operation.name` and `resource.name` from the OTel
span name for Datadog APM.

The processor captures the span name at creation as `operation.name`. If `update_name` is
called during the span's lifetime (e.g. after HTTP routing resolves a route template), the
final name becomes `resource.name` and `span.name` is restored to the starting value so
OTLP exporters carry the low-cardinality type name rather than the resolved route.

Active on all Datadog exporter paths — `datadog_agent`, `datadog_agent_otlp`, `datadog_otlp`,
and `datadog_otlp_grpc` — across simple, batch, and rate-limited processor types.
