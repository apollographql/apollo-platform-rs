# apollo-opentelemetry

OpenTelemetry configuration and exporter wiring for Apollo platform services.

Configure traces, metrics, and logs by supplying a YAML config block. The crate
resolves feature-gated exporters, wires processors, and builds the tracer, meter
and logger providers.

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
```

```rust,ignore
use apollo_configuration::ConfigParser;
use apollo_opentelemetry::{OpenTelemetryConfig, TelemetryBuilder};

let config: OpenTelemetryConfig = ConfigParser::builder().build()?.parse_yaml(yaml)?;
let telemetry = TelemetryBuilder::new(config).build()?;
```

## Feature flags

| Feature          | Description                                                          |
|------------------|----------------------------------------------------------------------|
| `otlp`           | OTLP exporters (HTTP and gRPC)                                       |
| `honeycomb`      | [Honeycomb](https://honeycomb.io) exporter                           |
| `new-relic`      | [New Relic](https://newrelic.com) exporter                           |
| `grafana-cloud`  | [Grafana Cloud](https://grafana.com/products/cloud/) exporter        |
| `datadog-otlp`   | Datadog OTLP exporters (local agent or cloud intake)                 |

## Datadog integration

- **[Exporter Paths](./datadog/exporters.md)** — agent OTLP and cloud OTLP intake
- **[Sampling](./datadog/sampling.md)** — the sampled stream and Datadog priorities
- **[APM Measuring](./datadog/apm-measuring.md)** — RED metrics and the `_dd.measured` tag
- **[Architecture](./datadog/architecture.md)** — how the pieces fit together
