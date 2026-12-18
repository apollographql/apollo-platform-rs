# Exporter Paths

## OTLP exporters (`datadog_otlp_http`, `datadog_otlp_grpc`)

Requires the `datadog-otlp` feature. Sends traces over OTLP to either a Datadog agent's OTLP
receiver or Datadog's cloud intake. Whether `api_key` is set decides which one the exporter
treats the endpoint as:

| `api_key` | Treated as | Receives |
|---|---|---|
| omitted | local agent | every span, tagged with its sampling priority |
| set | cloud intake | only the traces the configured sampler keeps |

Local agent (its OTLP receiver must be enabled in `datadog.yaml`):

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_http:
            endpoint: http://localhost:4318/v1/traces
```

Cloud intake over HTTP or gRPC:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          datadog_otlp_grpc:
            api_key: ${env.DD_API_KEY}
            endpoint: ${env.DD_OTLP_ENDPOINT}
```

The cloud intake endpoint depends on your Datadog site. Datadog documents the value to use in
[Sending traces without an Agent](https://docs.datadoghq.com/opentelemetry/setup/agentless/traces/),
and the site parameter for your account in [Datadog sites](https://docs.datadoghq.com/getting_started/site/).
Authentication uses the `dd-api-key` header, which the exporter sets from `api_key`.

Datadog derives the operation name, resource, span type and error tags of OTLP spans itself,
so these paths only add `_dd.measured` (see [APM Measuring](./apm-measuring.md)).
