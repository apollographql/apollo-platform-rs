# Datadog Integration

Three exporter paths are available, each suited to a different deployment topology:

| Config key              | Protocol         | Feature flag      | Requires         |
|-------------------------|------------------|-------------------|------------------|
| `datadog_native`        | Native msgpack   | `datadog`         | Local agent      |
| `datadog_otlp_http`     | OTLP HTTP        | `datadog-otlp`    | Local agent or API key |
| `datadog_otlp_grpc`     | OTLP gRPC        | `datadog-otlp`    | Local agent or API key |

Use **`datadog_native`** when a Datadog agent runs alongside the service. It carries the full
Datadog wire format, supports agent-side sampling priority, and enables adaptive rate feedback.

Use **`datadog_otlp_http`** or **`datadog_otlp_grpc`** when the agent has its OTLP receiver
enabled, or for agentless deployments where traces are sent directly to Datadog's intake
endpoints with an API key.

- [Exporter paths and configuration](./exporters.md)
- [Sampling](./sampling.md)
- [Span naming conventions](./span-naming.md)
- [APM measuring](./apm-measuring.md)
