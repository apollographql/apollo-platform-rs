# Datadog Integration

Three exporter paths are available, each suited to a different deployment topology:

| Config key              | Protocol         | Feature flag      | Requires         |
|-------------------------|------------------|-------------------|------------------|
| `datadog_agent`         | Native msgpack   | `datadog`         | Local agent      |
| `datadog_agent_otlp`    | OTLP HTTP        | `datadog`         | Local agent + OTLP receiver |
| `datadog_otlp`          | OTLP HTTP        | `datadog-otlp`    | Datadog API key  |
| `datadog_otlp_grpc`     | OTLP gRPC        | `datadog-otlp`    | Datadog API key  |

Use **`datadog_agent`** when a Datadog agent runs alongside the service. It carries the full
Datadog wire format, supports agent-side sampling priority, and enables adaptive rate feedback.

Use **`datadog_agent_otlp`** when the agent has its OTLP receiver enabled and you prefer the
OTLP wire format for consistency with other exporters.

Use **`datadog_otlp`** or **`datadog_otlp_grpc`** for agentless deployments where traces are
sent directly to Datadog's intake endpoints.

- [Exporter paths and configuration](./exporters.md)
- [Sampling](./sampling.md)
- [Span naming conventions](./span-naming.md)
- [APM measuring](./apm-measuring.md)
