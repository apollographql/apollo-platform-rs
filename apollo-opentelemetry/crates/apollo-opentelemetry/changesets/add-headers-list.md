---
type: feat
description: add headers_list to OTLP HTTP and gRPC exporter configs
---

OTLP HTTP and gRPC exporters now support a `headers_list` field as an alternative way to specify
headers. This accepts a comma-separated list of `name=value` pairs with percent-encoded values,
matching the format used by OpenTelemetry environment variables such as `OTEL_EXPORTER_OTLP_HEADERS`.

Example:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
            headers_list: "api-key=abc123,x-tenant=my-org"
```

When both `headers` and `headers_list` are specified, `headers` takes priority on duplicate keys.
