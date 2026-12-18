---
type: feat
description: send Datadog OTLP exporters to a local agent without an API key
---

`api_key` on `datadog_otlp_http` and `datadog_otlp_grpc` is now optional, and whether it is set
decides what the exporter receives:

- **Without `api_key`** the endpoint is treated as a local Datadog agent's OTLP receiver. It
  receives every span with its Datadog sampling priority.
- **With `api_key`** the endpoint is treated as Datadog's cloud intake. It receives only the
  traces the configured sampler keeps, so unsampled traces are never sent to, or billed by,
  the intake.

```yaml
exporter:
  datadog_otlp_http:
    endpoint: http://localhost:4318/v1/traces   # local agent: no api_key
```

Both paths add `_dd.measured`; Datadog derives operation names, resources and error tags for
OTLP spans itself.
