---
type: feat
description: wire Datadog agent OTLP exporter into the trace provider
---

Implements the `datadog_agent_otlp:` trace exporter, which sends spans over OTLP
HTTP to the local Datadog agent's OTLP receiver (no API key required):

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_agent_otlp:
            endpoint: http://localhost:4318
```

The agent must have its OTLP receiver enabled (`otlp_config.receiver.protocols.http.endpoint`
in `datadog.yaml`).
