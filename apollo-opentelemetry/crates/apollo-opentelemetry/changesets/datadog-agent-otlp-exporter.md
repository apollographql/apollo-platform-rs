---
type: feat
description: wire Datadog OTLP HTTP and gRPC exporters into the trace provider
---

Implements `datadog_otlp_http:` and `datadog_otlp_grpc:` trace exporters, which
send spans over OTLP to either the local Datadog agent or the Datadog cloud
intake. The `api_key` field is optional; omit it when sending to a local agent:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_http:
            endpoint: http://localhost:4318
```

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_http:
            api_key: ${env.DD_API_KEY}
            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
```

When sending to a local agent, the agent must have its OTLP receiver enabled
(`otlp_config.receiver.protocols.http.endpoint` in `datadog.yaml`).
