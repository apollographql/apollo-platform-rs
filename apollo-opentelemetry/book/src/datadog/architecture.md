# Datadog Integration Architecture

This document describes how the Datadog integration components fit together. It is
intended as a reading guide before reviewing the code — start here, then follow the
component references into the source.

## Component map

```mermaid
graph TD
    subgraph Config["Configuration (apollo-opentelemetry/config/)"]
        AgentCfg["DatadogAgentConfig\n(enabled, endpoint)"]
        SamplingCfg["AgentSamplingConfig\n(enabled, rate_feedback)"]
        OtlpCfg["DatadogOtlpConfig\n(enabled, endpoint, api_key)"]
        AgentCfg --> SamplingCfg
    end

    subgraph Providers["Tracer Provider (providers/traces.rs)"]
        Builder["TracerProviderBuilder"]
    end

    subgraph Sampling["Sampling (providers/datadog_agent_sampler.rs)"]
        BaseSampler["Base sampler\n(configured ratio)"]
        AgentSampler["DatadogAgentSampler\n(wraps base sampler)"]
        RateTable["RateTable\n(60 s TTL per-service)"]
        BaseSampler -->|"feeds into"| AgentSampler
        RateTable -->|"overrides ratio"| AgentSampler
    end

    subgraph Chain["Processor chain (per Datadog exporter)"]
        Measured["DatadogMeasuredProcessor\n(_dd.measured)"]
        Renaming["DatadogSpanRenamingProcessor\n(operation.name / resource.name)"]
        Filter["DatadogFilteringProcessor\n(non-Datadog exporters only)"]
        Batch["BatchSpanProcessor"]
        Measured --> Renaming --> Batch
    end

    subgraph Exporters["Exporters"]
        NativeExp["opentelemetry-datadog\n(/v0.5/traces  msgpack)"]
        OtlpExp["OTLP exporter\n(agent or cloud)"]
    end

    subgraph Feedback["Rate feedback (exporters/datadog_rate_feedback.rs)"]
        FeedbackClient["RateFeedbackClient\n(HTTP client wrapper)"]
    end

    subgraph Agent["Datadog Agent"]
        AgentProcess[":8126"]
    end

    Config --> Builder
    Builder -->|"agent_sampling.enabled"| AgentSampler
    Builder --> Chain
    AgentSampler -->|"replaces base sampler"| Builder
    Batch --> NativeExp
    Batch --> OtlpExp
    NativeExp -->|"POST /v0.5/traces"| FeedbackClient
    FeedbackClient --> AgentProcess
    AgentProcess -->|"rate_by_service"| FeedbackClient
    FeedbackClient -->|"update()"| RateTable
```

## Span processor chain

Every Datadog exporter arm wraps its inner processor in the same two processors:

```
DatadogMeasuredProcessor
  └─ DatadogSpanRenamingProcessor
       └─ BatchSpanProcessor (or Simple / RateLimited)
            └─ Exporter
```

The outermost processor runs first on `on_start` and last on `on_end`, but both processors
only do meaningful work in `on_end`, so the effective execution order for a span is:

1. **`DatadogSpanRenamingProcessor::on_start`** — records the span name in an internal
   `HashMap<SpanId, String>` before any `update_name` call can change it. The name is stored
   on the processor, not on the span, so it never appears in the `SpanData` seen by other exporters.
2. Span executes, framework may call `update_name` (e.g. after HTTP routing).
3. **`DatadogMeasuredProcessor::on_end`** — injects `_dd.measured` based on span kind.
4. **`DatadogSpanRenamingProcessor::on_end`** — removes the entry from the map, sets
   `operation.name`, conditionally sets `resource.name`, and restores `span.name`.
5. Span is batched and exported.

## Span lifecycle

Both processors act in `on_end`. `DatadogMeasuredProcessor` runs first and adds
`_dd.measured`, then `DatadogSpanRenamingProcessor` sets `operation.name` and
`resource.name`. The renaming processor also runs in `on_start` to capture the span
name before any `update_name` call can change it.

```mermaid
sequenceDiagram
    participant Instr as Instrumentation
    participant SDK as OTel SDK
    participant Meas as DatadogMeasuredProcessor
    participant Naming as DatadogSpanRenamingProcessor
    participant Exp as Exporter

    Instr->>SDK: start_span("http.server.request")
    SDK->>Meas: on_start(span)
    Meas->>Naming: on_start(span)
    Note over Naming: map[span_id] = "http.server.request"

    Note over Instr: request is routed
    Instr->>SDK: update_name("GET /users/123")
    Note over SDK: span.name = "GET /users/123"

    Instr->>SDK: end_span()
    SDK->>Meas: on_end(span name="GET /users/{id}")
    Note over Meas: _dd.measured = 1  (non-Internal span)
    Meas->>Naming: on_end(span name="GET /users/{id}", _dd.measured=1)
    Note over Naming: operation.name = "http.server.request"<br/>resource.name = "GET /users/{id}"<br/>span.name restored
    Naming->>Exp: on_end(span name="http.server.request", operation.name=..., resource.name=..., _dd.measured=1)
```

`resource.name` is only set when the final span name differs from the starting name —
that is, when `update_name` was called after routing. When they are the same, only
`operation.name` is added.

When no entry is in the map (spans that bypass `on_start`), `operation.name`
falls back to the span name at end time.

`span.name` is restored to the low-cardinality starting value so OTLP exporters send the
correct value in the proto span name field, not the high-cardinality route.

## Span naming in Datadog

Datadog APM uses two distinct name fields per span:

- **`operation.name`** — a low-cardinality type label (e.g. `http.server.request`). The service map and dashboard widgets group by this field. High-cardinality values here fragment the service topology into thousands of nodes.
- **`resource.name`** — a human-readable description of the specific work (e.g. `GET /users/{id}`). Individual traces display this as the span title.

OTel's `span.name` plays both roles in a single field. When a web framework calls `update_name` after routing, `span.name` becomes the route-specific string — correct for trace display but wrong for service map grouping.

`DatadogSpanRenamingProcessor` separates the two: the span's starting name (set at creation, before routing) becomes `operation.name`; if `update_name` was called, the final name becomes `resource.name` and `span.name` is restored to the starting value so OTLP exporters carry the low-cardinality label.

## APM measuring in Datadog

Datadog APM computes RED metrics (requests, errors, duration) per span. By default the agent generates these metrics only for root spans and service-entry spans — it skips intermediate spans to limit cardinality. Setting `_dd.measured: 1` on a span tells the agent to compute RED metrics for that span regardless of its position in the trace tree.

Without this tag, a `Server` span nested inside a root span would not appear in per-service RED metric aggregations, even though it represents a distinct service interaction.

`DatadogMeasuredProcessor` sets `_dd.measured: 1` for every non-`Internal` span and `_dd.measured: 0` for `Internal` spans. `Internal` spans represent framework internals not meaningful to end users; all other kinds represent service interactions worth measuring individually. Instrumentation can override this by setting the attribute explicitly before the span ends.

## Agent sampling and filtering

When `agent_sampling.enabled: true`, all spans reach the Datadog agent regardless of the
SDK sampler decision. `_sampling_priority_v1` on the root span conveys the intent.
Non-Datadog exporters must be protected from receiving dropped spans:

```mermaid
graph LR
    subgraph SDK["OTel SDK"]
        Span["Span"] -->|"RecordAndSample or RecordOnly"| AgentSampler
        AgentSampler -->|"_sampling_priority_v1 = 1 or 0"| Span
    end

    Span -->|"all recorded spans"| DatadogChain["Datadog processor chain\n→ Datadog agent"]

    Span --> FilterProc["DatadogFilteringProcessor"]
    FilterProc -->|"only sampled spans"| OtherChain["Other processor chain\n(OTLP, Honeycomb, ...)"]
```

`DatadogAgentSampler` wraps the configured base sampler. Spans the base sampler keeps are
returned as `RecordAndSample`; spans it drops are returned as `RecordOnly`:

- Base says keep → `RecordAndSample`, priority `1`
- Base says drop → `RecordOnly`, priority `0`

Both `RecordAndSample` and `RecordOnly` spans reach every processor's `on_end`, so the
Datadog exporter receives the full stream. `DatadogFilteringProcessor` checks `is_sampled()`
and discards `RecordOnly` spans before they reach non-Datadog exporters. Non-Datadog
processors are wrapped with `DatadogFilteringProcessor` when any Datadog exporter is active.

## Adaptive rate feedback

The Datadog agent returns a `rate_by_service` JSON map in the body of each `/v0.5/traces`
response. `RateFeedbackClient` wraps the HTTP client used by the native exporter and
intercepts this response to update `RateTable`:

```mermaid
sequenceDiagram
    participant Sampler as DatadogAgentSampler
    participant Table as RateTable
    participant Client as RateFeedbackClient
    participant AgentP as Datadog Agent

    Note over Sampler: fresh trace arrives
    Sampler->>Table: rate_for_service("my-svc")
    Table-->>Sampler: Some(0.42)  (or None if expired)
    Note over Sampler: uses 0.42 to set priority

    Note over Client: batch flushed
    Client->>AgentP: POST /v0.5/traces [spans]
    AgentP-->>Client: 200 {"rate_by_service": {"service:my-svc,env:": 0.35}}
    Client->>Table: update({"service:my-svc,env:": 0.35})
```

`RateTable` entries expire after 60 seconds. When expired or absent, `DatadogAgentSampler`
falls back to the configured base sampler rate. Parse failures log a warning and retain
the previous rates so a single bad response does not disrupt sampling.

## Exporter paths

| Config key | Protocol | Destination | Naming | Measuring | Agent sampling |
|---|---|---|---|---|---|
| `datadog_agent` | msgpack `/v0.5/traces` | local agent `:8126` | ✓ | ✓ | ✓ |
| `datadog_agent_otlp` | OTLP HTTP | local agent `:4318` | ✓ | ✓ | ✓ (no rate feedback) |
| `datadog_otlp` | OTLP HTTP | Datadog cloud | ✓ | ✓ | — |
| `datadog_otlp_grpc` | OTLP gRPC | Datadog cloud | ✓ | ✓ | — |

Rate feedback is only available on `datadog_agent` because the agent's `/v0.5/traces`
response carries `rate_by_service`. The OTLP endpoints do not.

## Feature flags

| Feature | Enables |
|---|---|
| `datadog` | `datadog_agent` exporter, agent sampling, adaptive rate feedback |
| `datadog-otlp` | `datadog_otlp`, `datadog_otlp_grpc`, `datadog_agent_otlp` exporters |

Both features share the span renaming and measured processors (compiled under
`cfg(any(feature = "datadog", feature = "datadog-otlp"))`).
