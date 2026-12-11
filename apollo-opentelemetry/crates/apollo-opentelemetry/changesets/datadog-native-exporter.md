---
type: feat!
description: rename the `datadog` span exporter to `datadog_native`
---

The `datadog` span exporter, which was accepted in configuration but failed at startup, is
renamed `datadog_native`. It is reserved for a native exporter to a local Datadog agent and still
fails at startup; use the `datadog_otlp_*` exporters to send traces to Datadog.

**Migration.** Rename `datadog:` to `datadog_native:` and remove its other fields. The agent
needs no API key, and the Datadog service, environment and version come from the OpenTelemetry
resource (`service.name`, `deployment.environment.name`, `service.version`). Each custom tag
becomes a `resource.attributes` entry, with the tag's key as `name` and its value as `value`.
Once available, the native exporter sends every resource attribute except `service.name` to the
agent as a span tag:

```yaml
# Before
exporter:
  datadog:
    api_key: ${env.DD_API_KEY}
    endpoint: http://localhost:8126
    service: checkout
    env: prod

# After
resource:
  attributes:
    - name: service.name
      value: checkout
    - name: deployment.environment.name
      value: prod
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_native:
            endpoint: http://localhost:8126
```

**API changes.** `ExporterKind::DatadogHttp` and `ExporterKind::DatadogGrpc` are renamed
`DatadogOtlpHttp` and `DatadogOtlpGrpc`, matching their configuration keys; they now appear as
`datadog_otlp_http` and `datadog_otlp_grpc` in exporter metrics and logs.
