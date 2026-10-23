---
type: feat
description: give every trace a Datadog sampling priority and send the agent every span
---

With a Datadog exporter configured, every span is tagged with a Datadog sampling priority
(`_sampling_priority_v1`). When a local Datadog agent is configured (a `datadog_otlp_*` exporter
without an `api_key`), spans the configured sampler rejects are recorded too, so the agent
receives the full stream, computes APM metrics from it, and keeps only the traces with a
positive priority.

The configured sampler still decides which traces are sampled: other exporters, including those
added in code through `TelemetryBuilder`, receive exactly the traces it keeps, as before. The
Datadog priority starts from that decision, and changes only what Datadog keeps: a priority received from an upstream service, including a user keep (`2`)
or reject (`-1`), is kept for the whole trace.

Priorities need the `datadog-otlp` feature, which is on by default.
