# Datadog Integration

Send traces to Datadog over OTLP, using HTTP or gRPC:

| Config key              | Protocol            | Feature flag      | Destination                                  |
|-------------------------|---------------------|-------------------|----------------------------------------------|
| `datadog_otlp_http`     | OTLP HTTP           | `datadog-otlp`    | Local agent (no `api_key`) or cloud intake (`api_key`) |
| `datadog_otlp_grpc`     | OTLP gRPC           | `datadog-otlp`    | Local agent (no `api_key`) or cloud intake (`api_key`) |

Configuring a Datadog exporter tags each trace with a Datadog sampling priority. A Datadog agent
computes APM metrics, so it needs every span, including those from traces it will not keep:

- **Local agents** (the OTLP exporters without an `api_key`) receive every span with its
  priority, and drop the traces the priority rejects. Configuring one makes the tracer record
  the spans the configured sampler rejects, instead of dropping them.
- **Datadog's cloud intake** (the OTLP exporters with an `api_key`) and **every other exporter**
  receive only the traces the configured sampler keeps. When the cloud intake is the only
  Datadog destination, rejected spans are dropped as usual.

See [Sampling](./sampling.md) for how the priority is chosen.
