# Architecture

How the Datadog exporters and sampler work together.

## Overview

```mermaid
graph TD
    subgraph Config["Configuration"]
        OtlpCfg["datadog_otlp_http / datadog_otlp_grpc\n(endpoint, api_key?)"]
    end

    subgraph Sampling["Sampling"]
        Configured["Configured sampler"]
        Priority["Datadog priority"]
        Configured -->|"sampled flag"| Priority
    end

    subgraph Otlp["datadog_otlp_*"]
        AgentOtlp["no api_key: every span"]
        CloudOtlp["api_key: sampled spans"]
    end

    Other["Other exporters\n(sampled spans)"]

    OtlpCfg --> Otlp
    Configured -->|"sampled spans"| Other
    Priority -->|"every span, with priority"| AgentOtlp
    Priority -->|"sampled spans, with priority"| CloudOtlp
```

## Sampling

When any Datadog exporter is configured, each new span gets two decisions:

1. The configured sampler alone decides whether the span is sampled.
2. The span gets a Datadog priority: the one an upstream service chose, if there is one;
   otherwise the sampled decision. The priority is written onto the span as
   `_sampling_priority_v1`, with `_dd.p.dm` when this service decided to keep the trace, and
   carried to child spans and downstream services.

When a local agent is configured (an OTLP exporter without an `api_key`), spans the configured
sampler rejects are still recorded, so the agent can compute APM metrics from every span.
Otherwise they are dropped as usual.

Trace-state entries from other vendors are carried over unchanged.

## What each destination receives

| Destination | Receives | Datadog tags added |
|---|---|---|
| `datadog_otlp_*` without `api_key` (local agent) | every span | `_dd.measured` |
| `datadog_otlp_*` with `api_key` (cloud intake) | sampled spans | `_dd.measured` |
| any other exporter, including those added in code | sampled spans | none |

Every span sent to a local agent carries its priority, which tells the agent whether to keep
the trace. Datadog derives span naming and error tags for OTLP spans itself.

## Why not Datadog's OpenTelemetry SDK

`datadog-opentelemetry` installs its own sampler on the tracer provider, and that sampler's
decisions govern every exporter on the provider, so traces Datadog drops would be lost to every
other exporter too. It is also built on an older OpenTelemetry release than this crate.
