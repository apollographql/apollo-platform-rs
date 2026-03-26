---
type: feat
description: add temporality_preference to OTLP exporter config
---

OTLP HTTP and gRPC exporters now support `temporality_preference`, which controls whether metrics are exported as `cumulative`, `delta`, or `low_memory` temporality. Defaults to `cumulative` per the OTLP specification.

```yaml
meter_provider:
  readers:
    - periodic:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
            temporality_preference: delta
```
