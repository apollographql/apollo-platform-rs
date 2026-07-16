# Span Naming

Datadog APM relies on two span fields that have no direct OpenTelemetry equivalent:

- **`operation.name`** — a low-cardinality label used to group spans in the APM service
  map and to define service entry points for RED metric computation.
- **`resource.name`** — a higher-cardinality label that identifies the specific operation
  (e.g. the route or query name). Displayed in the trace explorer alongside the operation name.

`DatadogSpanRenamingProcessor` derives both fields from the OTel span name automatically.

## How naming works

The processor captures the span name when the span starts. If the name changes during the
span's lifetime — typically via `update_name` after HTTP routing resolves a route template —
the starting name becomes `operation.name` and the final name becomes `resource.name`:

| Scenario | `operation.name` | `resource.name` |
|---|---|---|
| Name unchanged throughout | starting name | *(not set)* |
| Name updated via `update_name` | starting name | final name |

`span.name` is restored to the starting value on export so the OTLP proto span name field
carries the low-cardinality type rather than the high-cardinality route.

## Recommended span naming

Start spans with a stable, low-cardinality type name and call `update_name` once the
specific resource is known:

```rust
// Start with a stable type name.
let span = tracer.start("http.server.request");

// After routing resolves the route template:
span.update_name("GET /users/{id}");
```

This produces:

| Field | Value |
|---|---|
| `operation.name` | `http.server.request` |
| `resource.name` | `GET /users/{id}` |
| `span.name` (OTLP) | `http.server.request` |

Calling `update_name` with a fully-resolved path (`GET /users/12345`) rather than a
template makes `resource.name` high-cardinality and causes noise in APM aggregations.

## Which exporters apply naming

`DatadogSpanRenamingProcessor` wraps the exporter for all Datadog paths:

- `datadog_agent` — native msgpack exporter
- `datadog_agent_otlp` — agent OTLP exporter
- `datadog_otlp` / `datadog_otlp_grpc` — direct cloud OTLP exporters

No configuration is required; naming is applied automatically whenever a Datadog exporter
is present in the processor list.
