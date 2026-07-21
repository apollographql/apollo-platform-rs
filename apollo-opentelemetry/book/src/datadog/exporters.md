# Exporter Paths

## Native agent exporter (`datadog_native`)

Requires the `datadog` feature. Sends traces over the Datadog msgpack protocol to the
local agent's trace intake port (default `8126`).

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_native:
            endpoint: http://localhost:8126   # default
```

All fields are optional; the defaults work for a local agent on the standard port.

### Adaptive rate feedback

When `rate_feedback: true`, the exporter reads the `rate_by_service` map from each agent
flush response and uses those per-service rates to set sampling priorities on fresh traces,
overriding the base sampler rate. The agent adjusts these rates dynamically based on the
ingested volume, so sampling converges to the configured target without manual tuning.

```yaml
tracer_provider:
  sampler:
    trace_id_ratio_based:
      ratio: 0.1           # conservative fallback rate
  processors:
    - batch:
        exporter:
          datadog_native:
            agent_sampling:
              rate_feedback: true
```

Rates expire 60 seconds after the last successful flush response. When the table is empty
or stale, the base sampler rate is used as a fallback.

Rate feedback is only available on the `datadog_native` path.

---

## OTLP exporters (`datadog_otlp_http`, `datadog_otlp_grpc`)

Requires the `datadog-otlp` feature. Sends traces over OTLP to either the local Datadog
agent's OTLP receiver or Datadog's cloud intake. The `api_key` field is optional — omit it
when pointing at a local agent; supply it for cloud intake.

### HTTP

Local agent (OTLP receiver must be enabled in `datadog.yaml`):

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_http:
            endpoint: http://localhost:4318
```

Cloud intake:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_http:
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

OTLP exporters can be combined with the native agent exporter. A common setup sends all
spans to the agent for APM metrics while also forwarding sampled spans to Datadog's cloud
intake for long-term retention:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_native:
            agent_sampling:
              rate_feedback: true
    - batch:
        exporter:
          datadog_otlp_http:
            api_key: ${env.DD_API_KEY}
            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
```

In this configuration the native exporter receives all spans, while the OTLP exporter
receives only the spans the base sampler selects.
