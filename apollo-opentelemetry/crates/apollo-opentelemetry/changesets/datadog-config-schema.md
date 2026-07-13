---
type: feat!
description: replace Datadog exporter config stubs with the authoritative schema
---

Replaces the placeholder `datadog:` config block (which had incorrect fields
and returned a "not yet implemented" error at startup) with two correctly
shaped exporter configs:

**`datadog_agent:`** — sends traces to the local Datadog agent over the native
msgpack protocol. Fields: `enabled` (default `false`), `endpoint` (default
`http://localhost:8126`), and an `agent_sampling` sub-block with `enabled` and
`rate_feedback` booleans. Configuring `rate_feedback: true` without
`agent_sampling.enabled: true` is rejected at config parse time.

**`datadog_agent_otlp:`** — sends traces to the local Datadog agent's OTLP
HTTP receiver. Fields: `enabled`, `endpoint` (default `http://localhost:4318`),
and an `agent_sampling` sub-block with `enabled`.

Renames the agentless HTTP exporter's YAML key from `datadog_otlp_http:` to
`datadog_otlp:` for consistency — configurations using `datadog_otlp_http:`
must be updated to `datadog_otlp:`.
