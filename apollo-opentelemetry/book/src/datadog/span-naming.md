# Span Naming

Datadog APM relies on two span fields that have no direct OpenTelemetry equivalent:

- **`operation.name`** — a low-cardinality label used to group spans in the APM service
  map and to define service entry points for RED metric computation.
- **`resource.name`** — a higher-cardinality label that identifies the specific operation
  (e.g. the route or query name). Displayed in the trace explorer alongside the operation name.

The `DatadogSpanRenamingProcessor` derives both fields automatically, so no instrumentation
changes are needed.

## How naming works

Instrumentation libraries set the span name at creation to a low-cardinality type string
(e.g. `"http.server.request"`). HTTP framework middleware then calls `update_name` after
routing to set the specific route (e.g. `"GET /users/{id}"`).

The processor captures the span name at creation (`on_start`) before `update_name` can
change it. On `on_end`:

- The starting name becomes `operation.name` and is restored as the exported span name, so
  OTLP exporters send the correct low-cardinality value in the span name field.
- The final span name (after `update_name`) becomes `resource.name`.

When the starting name was not captured (e.g. instrumentations that do not go through the
standard span lifecycle), `operation.name` falls back to a value derived from span kind and
OTel semantic-convention attributes.

## operation.name fallback mapping

Rules apply in order; the first match wins:

| Condition | `operation.name` |
|-----------|-----------------|
| `SpanKind::Server` + `http.request.method` | `http.server.request` |
| `SpanKind::Client` + `http.request.method` | `http.client.request` |
| `db.system.name` present | `<db.system.name>.query` |
| `messaging.system` + `messaging.operation` present | `<messaging.system>.<messaging.operation>` |
| `SpanKind::Client` + `rpc.system` present (not `aws-api`) | `<rpc.system>.client.request` |
| `SpanKind::Server` + `rpc.system` present | `<rpc.system>.server.request` |
| `graphql.operation.type` present | `graphql.server.request` |
| Fallback | span kind as lowercase string (`server`, `client`, `producer`, `consumer`, `internal`) |

AWS API Gateway spans (`rpc.system = "aws-api"`) fall through to the fallback rule
intentionally — Datadog handles AWS API spans separately in the agent.

## resource.name

`resource.name` is the final OTel span name — the value after any `update_name` call. This
should be a low-ish cardinality label such as a route template (`POST /users/{id}`) rather
than a fully-resolved path (`POST /users/12345`), since `resource.name` appears in
cardinality-sensitive APM aggregations.

When the final span name is empty, `resource.name` falls back to the computed `operation.name`.

## Which exporters apply naming

`DatadogSpanRenamingProcessor` wraps the exporter for all Datadog paths:

- `datadog_agent` — native msgpack exporter
- `datadog_agent_otlp` — agent OTLP exporter
- `datadog_otlp` / `datadog_otlp_grpc` — direct cloud OTLP exporters

No configuration is required; naming is applied automatically whenever a Datadog exporter
is present in the processor list.
