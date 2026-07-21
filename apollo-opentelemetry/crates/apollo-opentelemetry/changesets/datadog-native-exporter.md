---
type: feat
description: wire Datadog native exporter into the trace provider
---

Implements the `datadog_native:` trace exporter using the native Datadog msgpack
protocol (v0.5 string-table encoding). Enabling the exporter requires only a
config change:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_native:
            endpoint: http://localhost:8126
```

The `service.name` resource attribute flows through to the Datadog `service`
field on every span, so the Datadog service map reflects the same name declared
in the OpenTelemetry resource.
