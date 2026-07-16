# apollo-opentelemetry

OpenTelemetry configuration and exporter wiring for Apollo platform services.

Configure traces, metrics, and logs by supplying a YAML config block. The crate
resolves feature-gated exporters, wires processors, and installs the global
tracer and meter providers.

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
```

```rust,no_run
use apollo_configuration::parse_yaml;
use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};

let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default())?;
let telemetry = Telemetry::new(config)?;
```

## Feature flags

| Feature          | Description                                                          |
|------------------|----------------------------------------------------------------------|
| `otlp`           | OTLP exporters (HTTP and gRPC)                                       |
| `honeycomb`      | [Honeycomb](https://honeycomb.io) exporter                           |
| `new-relic`      | [New Relic](https://newrelic.com) exporter                           |
| `grafana-cloud`  | [Grafana Cloud](https://grafana.com/products/cloud/) exporter        |
| `datadog-otlp`   | Datadog OTLP intake (agentless)                                      |
| `datadog`        | Datadog native agent exporter (msgpack protocol)                     |

## Datadog integration

- **[Exporter Paths](./datadog/exporters.md)** — native agent, agent OTLP, and direct cloud OTLP
- **[Sampling](./datadog/sampling.md)** — agent sampling, priority tags, and adaptive rate feedback
- **[Span Naming](./datadog/span-naming.md)** — operation and resource name conventions
- **[APM Measuring](./datadog/apm-measuring.md)** — RED metrics and the `_dd.measured` tag
