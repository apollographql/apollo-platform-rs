# Sampling

With a Datadog exporter configured, two decisions are made for every trace:

- **Sampled or not** — made by the configured sampler alone. It decides what non-Datadog
  exporters and Datadog's cloud intake receive, and is what the W3C `traceparent` header
  carries downstream.
- **The Datadog sampling priority** — sent to the Datadog agent as `_sampling_priority_v1`,
  which keeps the traces with a positive priority and drops the rest after computing APM
  metrics from them.

| Priority | Meaning |
|---|---|
| `2` | user keep |
| `1` | auto keep |
| `0` | auto reject |
| `-1` | user reject |

For a new trace the priority follows the sampled decision (`1` or `0`). A trace continued from
an upstream service using this crate keeps the priority that service chose, carried in the
`psr` entry of the W3C `tracestate` header.

When a local agent is configured (an OTLP exporter without an `api_key`), the tracer records
the spans the configured sampler rejects instead of dropping them, so the agent receives every
span. They are filtered out before they reach any exporter that should
only see sampled traces. When the cloud intake is the only Datadog destination, nothing needs
the rejected spans, so they are dropped as usual; their priority still travels downstream.

## Configured sampler

| Config key | Effect |
|---|---|
| `always_on` (default) | every trace is sampled |
| `always_off` | no trace is sampled |
| `trace_id_ratio_based` | a deterministic fraction of traces, by trace ID |
| `parent_based` | follows the parent's sampled flag; a root sampler decides for new traces |

```yaml
tracer_provider:
  sampler:
    parent_based:
      root:
        trace_id_ratio_based:
          ratio: 0.1
```
