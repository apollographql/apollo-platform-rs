# Exporter Paths

## Native agent exporter (`datadog_agent`)

Requires the `datadog` feature. Sends traces over the Datadog msgpack protocol to the
local agent's trace intake port (default `8126`).

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            endpoint: http://localhost:8126   # default
            agent_sampling:
              enabled: false                  # default
              rate_feedback: false            # default
```

All fields except `enabled` are optional. The defaults work for a local agent on the standard port.

### Agent sampling

When `agent_sampling.enabled: true`, every span is forwarded to the agent so it can compute
APM metrics from the full stream. Spans are tagged with a sampling priority
(`_sampling_priority_v1`) derived from the configured base sampler, and the agent uses that
priority to decide what to persist. Other configured exporters continue receiving only the spans
the base sampler selects.

```yaml
tracer_provider:
  sampler:
    trace_id_ratio_based:
      ratio: 0.1           # base rate: 10 %
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            agent_sampling:
              enabled: true
```

### Adaptive rate feedback

When `rate_feedback: true`, the exporter reads the `rate_by_service` map from each agent
flush response and uses those per-service rates to set sampling priorities on fresh traces,
overriding the base sampler rate. The agent adjusts these rates dynamically based on the
ingested volume, so sampling converges to the configured target without manual tuning.

Requires `agent_sampling.enabled: true`. Only available on the `datadog_agent` path.

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            agent_sampling:
              enabled: true
              rate_feedback: true
```

Rates expire 60 seconds after the last successful flush response. When the table is empty
or stale, the base sampler rate is used as a fallback.

---

## Agent OTLP exporter (`datadog_agent_otlp`)

Requires the `datadog` feature. Sends traces over OTLP HTTP to the local agent's OTLP
receiver (default port `4318`). The agent's OTLP receiver must be enabled:

```yaml
# datadog agent configuration (datadog.yaml)
otlp_config:
  receiver:
    protocols:
      http:
        endpoint: 0.0.0.0:4318
```

Service configuration:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_agent_otlp:
            enabled: true
            endpoint: http://localhost:4318   # default
            agent_sampling:
              enabled: false                  # default
```

Agent sampling works the same as for `datadog_agent`, but `rate_feedback` is not available
on this path (the OTLP response does not carry the `rate_by_service` map).

---

## Direct OTLP exporters (`datadog_otlp`, `datadog_otlp_grpc`)

Requires the `datadog-otlp` feature. Sends traces directly to Datadog's OTLP intake
endpoints without a local agent. An API key is required.

### HTTP

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp:
            api_key: ${env.DD_API_KEY}
            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
```

### gRPC

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_grpc:
            api_key: ${env.DD_API_KEY}
            endpoint: https://trace-otlp.intake.datadoghq.com:4317
```

### Endpoints by region

| Site  | HTTP                                                                 | gRPC                                              |
|-------|----------------------------------------------------------------------|---------------------------------------------------|
| US1   | `https://trace-otlp.intake.datadoghq.com/api/v0.2/traces`           | `https://trace-otlp.intake.datadoghq.com:4317`    |
| EU1   | `https://trace-otlp.intake.datadoghq.eu/api/v0.2/traces`            | `https://trace-otlp.intake.datadoghq.eu:4317`     |
| US3   | `https://trace-otlp.intake.us3.datadoghq.com/api/v0.2/traces`       | `https://trace-otlp.intake.us3.datadoghq.com:4317`|
| US5   | `https://trace-otlp.intake.us5.datadoghq.com/api/v0.2/traces`       | `https://trace-otlp.intake.us5.datadoghq.com:4317`|
| AP1   | `https://trace-otlp.intake.ap1.datadoghq.com/api/v0.2/traces`       | `https://trace-otlp.intake.ap1.datadoghq.com:4317`|
| GOV   | `https://trace-otlp.intake.ddog-gov.com/api/v0.2/traces`            | `https://trace-otlp.intake.ddog-gov.com:4317`     |

### Mixing exporters

Direct OTLP exporters can be combined with the native agent exporter. A common setup sends
all spans to the agent for APM metrics while also forwarding sampled spans to Datadog's cloud
intake for long-term retention:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_agent:
            enabled: true
            agent_sampling:
              enabled: true
              rate_feedback: true
    - batch:
        exporter:
          datadog_otlp:
            api_key: ${env.DD_API_KEY}
            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
```

In this configuration the native exporter receives all spans, while the OTLP exporter
receives only the spans the base sampler selects.
