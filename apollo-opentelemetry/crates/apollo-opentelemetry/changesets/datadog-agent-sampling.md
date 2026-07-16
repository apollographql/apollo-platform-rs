---
type: feat
description: add Datadog agent sampling
---

Adds Datadog agent sampling support, selectable per exporter via
`agent_sampling.enabled: true` in the exporter config.

When agent sampling is enabled the tracer provider uses `DatadogAgentSampler`
as its sampler. This wrapper always records every span so the Datadog agent
sees the full trace stream, and encodes the base sampler's decision in the W3C
tracestate as `psr` (priority sampling result) and as the
`_sampling_priority_v1` span attribute. Inbound `psr` from remote
Datadog-instrumented services is preserved without re-sampling, keeping
priority consistent across distributed traces.

Non-Datadog exporters (OTLP, Honeycomb, etc.) are wrapped in
`DatadogFilteringProcessor`, which forwards only spans where `psr=true`, so
those destinations see only the sampled subset rather than the full stream.

Configuring more than one `datadog_agent` exporter is rejected at startup with
`DuplicateDatadogNativeExporter`, since dual instances would double-send every
trace.
