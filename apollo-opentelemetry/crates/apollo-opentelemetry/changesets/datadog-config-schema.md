---
type: feat!
description: add Datadog exporter configuration schema
---

Adds three Datadog trace exporter configs under `tracer_provider.processors[].batch.exporter`:

**`datadog_native:`** — sends traces to the local Datadog agent using the native
msgpack protocol. Fields: `endpoint` (default `http://localhost:8126`) and an
optional `agent_sampling` sub-block with a `rate_feedback` boolean (default
`false`). Enable `rate_feedback: true` to have the exporter read per-service
sample rates from agent responses and apply them adaptively.

**`datadog_otlp_http:`** — sends traces over OTLP HTTP. Fields: `endpoint`
and an optional `api_key`. Omit `api_key` when pointing at a local agent
OTLP receiver; supply it when sending to Datadog cloud intake.

**`datadog_otlp_grpc:`** — sends traces over OTLP gRPC. Same fields as
`datadog_otlp_http:`.

Agent sampling (forwarding all spans with `_sampling_priority_v1` tags so the
Datadog agent can make sampling decisions) is active on all three exporter paths.
