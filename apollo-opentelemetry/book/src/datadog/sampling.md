# Sampling

## Background: Datadog priority sampling

Datadog uses a `_sampling_priority_v1` tag on the root span of a trace to communicate
sampling intent:

- `1` — keep this trace
- `0` — drop this trace (the agent may still use it for metric computation, but will not
  store it)

When the native `datadog_agent` exporter is in use and agent sampling is enabled, every
span reaches the agent regardless of the configured base sampler. The priority tag tells
the agent which traces the application considered sampled.

## Base sampler

The base sampler determines the default sampling decision for each trace. With agent sampling
disabled (standard mode), it decides which spans reach the exporter. With agent sampling enabled,
every span reaches the agent and the base sampler's decision sets `_sampling_priority_v1`.

| Config key | Effect |
|---|---|
| `always_on` (default) | All traces sampled — priority `1` for every trace |
| `always_off` | No traces sampled — priority `0` for every trace |
| `trace_id_ratio_based` | Deterministic fraction sampled based on trace ID |
| `parent_based` | Propagates the parent's decision; applies a configurable root sampler for traces with no parent |

`always_on` is the default, which samples every trace. Switch to `trace_id_ratio_based` for
production to control volume, and use `rate_feedback` to let the agent tune the rate automatically.

`parent_based` is useful when upstream services already make sampling decisions and you want to
respect them. Configure a root sampler for traces that arrive from non-Datadog services or
originate locally:

```yaml
tracer_provider:
  sampler:
    parent_based:
      root:
        trace_id_ratio_based:
          ratio: 0.1   # for root spans with no sampled parent
```

## Sampling models

### Standard (no agent sampling)

The SDK base sampler makes keep/drop decisions. Only sampled spans reach the Datadog agent.
This is the default — `agent_sampling.enabled: false`.

```yaml
tracer_provider:
  sampler:
    trace_id_ratio_based:
      ratio: 0.1   # 10 % of traces
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
```

### Priority sampling (`agent_sampling.enabled: true`)

All spans reach the agent. The base sampler's decision sets `_sampling_priority_v1`
(`1` = keep, `0` = drop). Other configured exporters (OTLP, Honeycomb, etc.) continue
receiving only the spans the base sampler keeps, via an internal filtering processor.

```yaml
tracer_provider:
  sampler:
    trace_id_ratio_based:
      ratio: 0.1
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            agent_sampling:
              enabled: true
    - batch:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318   # only receives 10 % of spans
```

Inbound sampling priorities propagated from remote Datadog-instrumented services (via the
W3C tracestate `psr` key) are preserved without re-sampling, so priority remains consistent
across service boundaries.

### Adaptive rate feedback (`rate_feedback: true`)

The recommended model for the `datadog_agent` exporter. The agent returns a
`rate_by_service` map with each flush response; the sampler reads these rates for fresh
traces instead of the configured base rate. The agent adjusts the rates dynamically based
on ingested volume, so throughput converges to Datadog's configured target without manual
tuning.

```yaml
tracer_provider:
  sampler:
    trace_id_ratio_based:
      ratio: 0.1       # conservative fallback rate
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            agent_sampling:
              enabled: true
              rate_feedback: true
```

The base sampler rate acts as a fallback when:

- The rate table has never been populated (service just started)
- Rates expired — no successful flush in the past 60 seconds

`rate_feedback` is only available on the `datadog_agent` path. The `datadog_agent_otlp`
exporter does not carry the `rate_by_service` map in its response.

## Overriding per trace

When `agent_sampling.enabled: true`, the agent's keep/drop decision for a trace is driven by
`_sampling_priority_v1` on the root span. Instrumentation can override this by setting the
attribute before the root span ends:

```rust
// Force keep — store this trace regardless of the configured rate.
span.set_attribute(KeyValue::new("_sampling_priority_v1", 1i64));

// Force drop — discard this trace even if the rate would have kept it.
span.set_attribute(KeyValue::new("_sampling_priority_v1", 0i64));
```

The attribute set by instrumentation takes precedence because it overwrites the value placed
by the sampler at span creation. This works on the `datadog_agent` and `datadog_agent_otlp`
paths; on the OTLP cloud paths (`datadog_otlp`, `datadog_otlp_grpc`) sampling is controlled
by the base sampler and Datadog's ingest-side rules.

## Propagation

Sampling priority flows through traces via the W3C tracestate header. When a service
receives a request from another Datadog-instrumented service, the inbound `psr` value is
preserved as-is so the entire trace carries a consistent priority.

Set a sensible base rate as a fallback for traces that arrive from non-Datadog services
(or that originate locally with no inbound context).
