---
type: feat
description: add Datadog agent sampling
---

All Datadog exporters (`datadog_native`, `datadog_otlp_http`, `datadog_otlp_grpc`)
now use `DatadogAgentSampler` as their sampler. This wrapper always records every
span so the Datadog agent sees the full trace stream, and encodes the base
sampler's decision in the W3C tracestate as `psr` (priority sampling result) and
as the `_sampling_priority_v1` span attribute. Inbound `psr` from remote
Datadog-instrumented services is preserved without re-sampling, keeping priority
consistent across distributed traces.

Non-Datadog exporters (OTLP, Honeycomb, etc.) are wrapped in
`DatadogFilteringProcessor`, which forwards only spans where `psr=true`, so
those destinations see only the sampled subset rather than the full stream.

Configuring more than one `datadog_native` exporter is rejected at startup with
`DuplicateDatadogNativeExporter`, since dual instances would double-send every
trace.
