# Observability Conventions

This document defines the OpenTelemetry naming convention used by every
`apollo-*` crate that emits spans, metrics, or logs. The goal is that
operators, dashboards, and reviewers don't have to translate between bespoke
names across crates.

## Decision flow

```mermaid
flowchart TD
    Start([Adding instrumentation]) --> Semconv{Subsystem covered<br/>by an OTel semantic<br/>convention?}
    Semconv -->|Yes| UseSemconv[Tier 1: use semconv exactly:<br/>names, attributes, units]
    Semconv -->|No| Existing{Existing<br/>apollo.subsystem.* metric<br/>measures the same thing?}
    Existing -->|No| NewMetric[Tier 2: define a new metric<br/>under apollo.subsystem.*]
    Existing -->|Yes| Shape{Same attribute schema,<br/>same perspective,<br/>same physical observable?}
    Shape -->|No| NewMetric
    Shape -->|Yes| Share[Share the existing metric;<br/>add a discriminator attribute]
```

Two tiers:

- **Tier 1 — covered by OTel semconv** (HTTP, gRPC, DB, messaging, RPC, DNS,
  etc.): follow the spec exactly. References:
  [`apollo-http-server`](../apollo-http/crates/apollo-http-server/),
  [`apollo-http-client`](../apollo-http/crates/apollo-http-client/),
  [`apollo-redis-client`](../apollo-redis-client/).
- **Tier 2 — apollo-internal** (blocking dispatch, QoS limits, query planning,
  anything bespoke): use the `apollo.<subsystem>.*` namespace. References:
  [`apollo-blocking`](../apollo-blocking/crates/apollo-blocking/),
  [`apollo-qos`](../apollo-qos/crates/apollo-qos/).

When in doubt, check the [OTel semconv index](https://opentelemetry.io/docs/specs/semconv/)
before inventing a name.

## Tier 1 — semconv

Take every name from `opentelemetry_semantic_conventions::{metric, attribute}`
so a typo is a compile error. Use the spec's units (`s`, `By`) and
requirement levels (required / conditionally required / opt-in).

Practices:

- **Check related semconv namespaces for design help.** When semconv doesn't
  cover the exact thing you're emitting, scan the nearest related spec first
  (`messaging.*` for queue-like flows, `db.client.*` for pool semantics,
  `http.*` for request/response shape). Even if you end up in Tier 2, the
  related semconv usually tells you what to name the noun, how to split, and
  which discriminator attributes already exist.
- **No custom attributes under a semconv namespace.** `http.x_apollo_session_id`
  is wrong — a future semconv revision could collide. Put custom attributes
  under `apollo.<subsystem>.*` (Tier 2).
- **No non-standard attributes on signals you don't own.** Don't decorate the
  semconv-defined http server span, a hyper trace, or a third-party metric
  with your own attributes — emit your own span or metric instead. Generic
  semconv attributes (`error.type`, etc.) are cross-component by design and
  exempt.

## Tier 2 — `apollo.*`

When no semconv exists, use the `apollo.<subsystem>.*` namespace. **A component
uses one namespace for all its signals** — spans, metrics, and logs share
the prefix, so a query for `apollo.blocking` returns everything emitted by
apollo-blocking.

### Names

- **Format.** `apollo.<subsystem>.<noun>` (or
  `apollo.<subsystem>.<noun>.<noun>` for nested concepts). Lowercase,
  dot-separated. Span names use the same pattern.
- **Snake_case inside each dot-delimited component** (`apollo.qos.rate_limit.requests`,
  not `rate-limit` or `ratelimit`). Use underscore for a single concept;
  use dot for namespace hierarchy — `rate_limit` is one thing, `rate.limit`
  would imply a `limit` property of a `rate` namespace.
- **Plural when the name *is* the thing being counted, singular when it
  names a property.** `apollo.qos.rate_limit.requests` (a count of
  requests) is plural; `apollo.blocking.task.duration` (a property of each
  task) is singular. The same distinction explains why semconv has both
  `http.server.active_requests` (UpDownCounter, plural) and
  `db.client.connection.count` (UpDownCounter, singular) — instrument
  type doesn't decide it, what the name refers to does. Unit annotations
  in braces stay singular regardless (`{request}`, `{connection}`).
- **No `_total` suffix on counters** — confuses delta backends; the
  Prometheus exporter adds it for that backend when needed.
- **No name reuse.** Two metrics, two spans, or two events MUST NOT share a
  name.
- **Span events use the span's prefix** (`apollo.blocking.task.cancelled`).
- **Common shapes from semconv** are worth re-using as analogies:
  `<operation>.duration` (histogram), `<entity>.limit / usage / utilization`
  (capacity trio), `<entity>.time` (monotonic time), `<entity>.io`
  (bidirectional flow).

### When to split a metric

The non-obvious choice is whether a new measurement deserves its own metric
or shares an existing one with a discriminator attribute.

**Split** when *any* of these differ from an existing metric:

- **Attribute schema** — if you can name one attribute that belongs on one
  operation and not the other, split. Strongest signal; usually settles
  edge cases on its own.
- **Perspective** — server vs client, request vs response. Per OTel, request
  and response are *namespace elements* (`http.server.request.body.size` vs
  `http.server.response.body.size`), not a `direction` discriminator value.
- **Physical observable** — body size vs duration; in-flight count vs
  duration histogram; connection-create time vs operation duration.

**Share with a discriminator attribute** when same mechanism, varying inputs:
SQL operations on `db.client.operation.duration` (SELECT vs INSERT vs UPDATE,
discriminated by `db.operation.name`); messaging operations on
`messaging.client.operation.duration` (send vs receive vs publish,
discriminated by `messaging.operation.type`).

### Attributes

Every attribute on an `apollo.*` signal SHOULD be namespaced. The OTel
[naming spec](https://opentelemetry.io/docs/specs/semconv/general/naming/)
says: *"Use namespacing. Delimit the namespaces using a dot character"* and
recommends application developers prefix custom attribute names with their
application or company name. The same key applies to both metrics and spans
on the same signal — don't pick one depth for metrics and a different one
for spans.

Pick the depth by treating an attribute as `{object}.{property}` — the
namespace identifies the most specific *thing* the attribute is a property
of. The spec uses `file.owner.name` over `file.owner`,
`system.network.packet.dropped` over `system.network.dropped`, and
`db.client.connection.pool.name` over `db.name`.

Apollo attributes follow the same shape:

- **Object-level** (`apollo.<subsystem>.<object>.<attr>`) — the common case.
  Name the object the attribute is a property of: `apollo.blocking.pool.name`
  (a pool's name), `apollo.qos.rate_limit.reason` (the rate limiter's
  rejection reason).
- **Subsystem-level** (`apollo.<subsystem>.<attr>`) — reserved for the rare
  case where an attribute genuinely belongs to the subsystem itself, not
  to any object inside it.

When in doubt, use the most specific namespace you can.

Other rules:

- **Singular for single-entity attributes; plural with array type for
  collections** — `host.name` (single) vs `process.command_args` (array).
- **`name` discriminator pattern.** When one metric is shared across multiple
  configured instances of the same component (rate limiters, blocking pools),
  use `apollo.<subsystem>.<object>.name` to distinguish them — matching
  semconv's `db.client.connection.pool.name` precedent. Supplied at
  construction time, bounded by what operators configure — never derived
  from a request value (paths, customer IDs, query hashes — that's a
  cardinality blow-up). Make it a required constructor argument, not an
  `Option`.
### Units

UCUM codes:

- `s` for durations — record `f64` seconds; never `ms` / `ns` / ticks.
- `By` for bytes.
- Annotation units in braces for unitless counters: `{request}`,
  `{connection}`, `{task}` — singular noun matching the thing counted.

### Descriptions

One sentence, present tense, operator-facing. Match the tone of OTel semconv
descriptions. Skip implementation detail ("counter incremented in the drop
guard"), internal references (ticket keys, PR numbers), and editorial
qualifiers ("currently", "for now").

```rust
.with_description("Number of HTTP requests in flight")
.with_description("Wall-clock duration of blocking tasks dispatched")
```

### Logs and events

OTel models logs and events as one signal, but they serve different
purposes:

- **Events** are log records emitted inside a span context. They carry the
  trace ID and are sampled with the trace. Use events for per-request
  signals you want to debug alongside a trace: "rate limit hit", "circuit
  breaker opened", "task cancelled".
- **Logs** are log records emitted outside a span context. They aren't
  subject to trace sampling, so operators see them every time. Use logs
  for low-frequency, request-independent information: lifecycle ("server
  started on :4000"), config reloads, shutdown messages.

Pick the right one before naming — a per-request signal emitted outside a
trace context gets lost in the noise; a startup message tied to a trace
gets dropped when the trace samples out.

**Naming and shape** (apply to both):

- **Event names.** When a record carries a name (`event.name`), use
  `apollo.<subsystem>.<event>` (Tier 2) or the semconv-defined name like
  `exception` (Tier 1). Same shape as span and metric names — lowercase,
  dot-separated, snake_case within components, singular by default.
- **Attributes.** Same rules as for spans and metrics. Namespace under
  `apollo.<subsystem>.*` or use semconv attributes. Don't add `trace_id` /
  `span_id` — the SDK correlates events emitted inside a span
  automatically.
- **Body.** Operator-facing sentence, present tense; same tone as a metric
  description. Put high-cardinality or dynamic values in attributes, not
  the body, so operators can query and aggregate them.
- **Severity.** Standard OTel levels (TRACE/DEBUG/INFO/WARN/ERROR/FATAL).
  Reserve ERROR for conditions an operator should investigate; reserve
  FATAL for crash-equivalent conditions.

### Code organisation

- **Instrumentation scope per crate.** Don't make up your own instrumentation
  scopes, but use `default_instrumentation_scope!()` from
  `apollo-opentelemetry`. It uses the crate name and version as the scope.
  Pass the returned scope to `meter_with_scope` / `tracer_with_scope`.
- **One recording site per metric instrument.** Each instrument's `.add()` /
  `.record()` / `.observe()` appears once in the codebase, routed through a
  typed guard or helper (`LimitCounter::request_guard`,
  `HistogramExt::record_duration_on_drop`). Scattered call sites fragment
  attribute schemas and hide skip-/double-counting bugs.

## Worked example — `apollo-qos` rename

Before — single shared counter with a wrong-shaped namespace, half-qualified
attribute prefix, and three limit kinds with diverging schemas collapsed onto
a `kind` discriminator:

```rust
// ❌
meter.u64_counter("apollo.platform.qos.limits.requests")
    .with_unit("{request}")
    .build();

counter.add(1, &[
    KeyValue::new("limit.kind",   kind),    // "rate" | "concurrency"
    KeyValue::new("limit.name",   name),    // user-supplied label
    KeyValue::new("limit.status", status),  // "accepted" | "rejected"
]);
```

After — each limit kind gets its own metric so it can carry kind-specific
attributes (rate limiting has a rejection reason; concurrency limiting has
nothing comparable; body-size limiting splits one more level by request /
response per the perspective rule):

```rust
// Rate limiting.
meter.u64_counter("apollo.qos.rate_limit.requests").with_unit("{request}").build();
counter.add(1, &[
    KeyValue::new("apollo.qos.rate_limit.name",   name),
    KeyValue::new("apollo.qos.rate_limit.status", status),
    KeyValue::new("apollo.qos.rate_limit.reason", reason),  // "token_bucket_exhausted", …
]);

// Concurrency limiting (no `reason` — only one cause of rejection).
meter.u64_counter("apollo.qos.concurrency_limit.requests").with_unit("{request}").build();
counter.add(1, &[
    KeyValue::new("apollo.qos.concurrency_limit.name",   name),
    KeyValue::new("apollo.qos.concurrency_limit.status", status),
]);

// Body-size limiting on request bodies (response side gets its own counter
// at apollo.qos.body_size_limit.response.requests).
meter.u64_counter("apollo.qos.body_size_limit.request.requests").with_unit("{request}").build();
counter.add(1, &[
    KeyValue::new("apollo.qos.body_size_limit.request.name",   name),
    KeyValue::new("apollo.qos.body_size_limit.request.status", status),
    KeyValue::new("apollo.qos.body_size_limit.request.bytes",  bytes),
]);
```

The per-mechanism split is "different attribute schema → split". The
per-direction split inside body-size limiting is "different perspective →
split" (request and response as namespace elements, not a discriminator).

## Reviewer checklist

- [ ] **Tier 1**: every semconv name comes from
      `opentelemetry_semantic_conventions::{metric, attribute}` (or the spec
      string if a constant is missing). No custom attributes under semconv
      namespaces.
- [ ] **Tier 2 name shape**: `apollo.<subsystem>.<noun>` — lowercase,
      snake_case within components, no `_total`, singular unless the unit is
      a count-noun, no name reuse.
- [ ] **Attribute keys namespaced** as `{object}.{property}`. Deeper when an
      attribute is specific to one signal.
- [ ] **Split-vs-share follows the decision flow**: new metric only when
      perspective, observable, or attribute schema differs.
- [ ] **`apollo.<subsystem>.<object>.name` discriminator** is construction-time
      and bounded (not request-derived), required not optional.
- [ ] **No graffiti on signals you don't own** — no custom attributes on
      semconv or third-party spans/metrics; emit your own instead.
- [ ] **Events vs logs**: per-request signals emit as events inside a span;
      lifecycle / admin signals emit as logs outside. `event.name` (when set)
      follows the same `apollo.*` or semconv shape; high-cardinality values
      are in attributes, not the body; severity is mapped accurately.
- [ ] **Plumbing**: `default_instrumentation_scope!()` for the scope; one
      recording site per metric; descriptions operator-facing.

## References

- [OTel semantic conventions index](https://opentelemetry.io/docs/specs/semconv/)
- [Naming (attributes and metrics)](https://opentelemetry.io/docs/specs/semconv/general/naming/)
- [UCUM unit codes](https://ucum.org/ucum)
