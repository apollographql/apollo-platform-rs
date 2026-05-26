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

Use semconv names verbatim. Source them from the published registry so a
typo is caught at build time, not as a wrong-named series in a dashboard
weeks later. Use spec units (`s`, `By`) and requirement levels (required /
conditionally required / opt-in).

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
  semconv-defined http server span or any third-party span or metric with
  your own attributes — emit your own span or metric instead. Generic
  semconv attributes (`error.type`, etc.) are cross-component by design and
  exempt.

## Tier 2 — `apollo.*`

When no semconv exists, use the `apollo.<subsystem>.*` namespace. **A component
uses one namespace for all its signals** — spans, metrics, and logs share
the prefix, so a query for `apollo.blocking` returns everything emitted by
apollo-blocking.

### Names

- **Format.** `apollo.<subsystem>.<noun>` for a flat concept;
  `apollo.<subsystem>.<noun>.<noun>` (and deeper) when the concept is
  nested. Examples: `apollo.blocking.task.duration` (Tier 2),
  `http.server.request.duration` (semconv, nested four deep). Lowercase,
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
  edge cases on its own. apollo-qos splits rate-limit from concurrency on
  this basis: rate-limit carries a `reason` attribute, concurrency doesn't
  (worked example below).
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
  use `apollo.<subsystem>.<object>.name` to distinguish them.
  - Components must be supplied the discriminator at construction time.
  - Discriminators must not be user-configurable via YAML or environment
    variables.

### Units

UCUM codes:

- `s` for durations — fractional seconds, never milliseconds, nanoseconds,
  or ticks.
- `By` for bytes.
- Annotation units in braces for unitless counters: `{request}`,
  `{connection}`, `{task}` — singular noun matching the thing counted.

### Descriptions

One sentence, present tense, operator-facing. Match the tone of OTel semconv
descriptions. Skip implementation detail, internal references (ticket keys,
PR numbers), and editorial qualifiers ("currently", "for now").

- "Number of HTTP requests in flight"
- "Wall-clock duration of blocking tasks dispatched"

### Logs and events

OTel models logs and events as one signal, but they serve different
purposes. Pick the right one before naming:

- **Events** are log records emitted inside a span context. They carry the
  trace ID and are sampled with the trace. Use events for per-request
  signals you want to debug alongside a trace — "rate limit hit", "circuit
  breaker opened", "task cancelled". The same signal emitted outside a
  trace context gets lost in the noise.
- **Logs** are log records emitted outside a span context. They aren't
  subject to trace sampling, so operators see them every time. Use logs
  for low-frequency, request-independent information: lifecycle ("server
  started on :4000"), config reloads, shutdown messages. A startup
  message tied to a trace would be dropped when the trace samples out.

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
  Map to operational intent:
  - **TRACE** — wire-level or per-step detail. Off in production;
    reserve for reproducing a specific bug.
  - **DEBUG** — per-request decision points (cache miss, retry, fallback
    chosen). Off in production by default.
  - **INFO** — one-shot lifecycle and state-transition markers a curious
    operator might glance at (server started, config loaded). On in
    production. Don't use for per-request signals — emit events.
  - **WARN** — degraded behaviour the system handles cleanly (retry,
    fallback, request rejected by policy, partial failure). Not
    actionable in isolation; useful when its rate climbs.
  - **ERROR** — an operation didn't complete or completed wrong; an
    operator should investigate. Should drive alerting at scale. Don't
    use for conditions the system handles cleanly — that's WARN.
  - **FATAL** — cannot recover; the process will exit or correctness is
    compromised. Should be rare; drives paging.

apollo-blocking emits an `apollo.blocking.task.cancelled` span event when
a blocking task is dropped before it completes:

```
event.name:  apollo.blocking.task.cancelled
```

The event has no body or attributes — the parent `apollo.blocking.task`
span already carries `apollo.blocking.name` and `apollo.blocking.result`,
so the event only needs to identify *what happened*. A standalone log
record outside a span context would need to carry its own body
("Configuration reloaded") and any operator-relevant attributes.

### Code organisation

- **One instrumentation scope per crate.** Every signal a crate emits
  carries the same `scope.name` / `scope.version`. Route through the
  platform's shared scope helper rather than minting ad-hoc scopes.
- **One recording site per instrument.** Each metric is updated in one
  place — a typed guard or helper — not scattered across call sites.
  Scattered sites fragment attribute schemas and hide skip- and
  double-counting bugs.

## Worked example — limit counters

**Bad** — one counter, three rules broken at once:

```
metric:      apollo.platform.qos.limits.requests
instrument:  counter
unit:        {request}
attributes:  limit.kind     # "rate" | "concurrency"
             limit.name     # user-supplied label
             limit.status   # "accepted" | "rejected"
```

1. `apollo.platform.qos.*` adds a `.platform.` infix no other crate uses;
   Tier 2 is `apollo.<subsystem>.<noun>`.
2. `limit.*` attribute keys are short-prefixed instead of being namespaced
   under the metric they belong to.
3. Rate, concurrency, and body-size limiting share one counter via a `kind`
   discriminator even though each has a different attribute schema.

**Good** — one metric per mechanism, attributes namespaced to the metric:

```
metric:      apollo.qos.rate_limit.requests
instrument:  counter
unit:        {request}
attributes:  apollo.qos.rate_limit.name
             apollo.qos.rate_limit.status
             apollo.qos.rate_limit.reason   # "token_bucket_exhausted", …
```

Rate-limit carries `reason`; the others don't. **Different attribute
schema → split.**

```
metric:      apollo.qos.concurrency_limit.requests
instrument:  counter
unit:        {request}
attributes:  apollo.qos.concurrency_limit.name
             apollo.qos.concurrency_limit.status
```

```
metric:      apollo.qos.body_size_limit.request.requests
instrument:  counter
unit:        {request}
attributes:  apollo.qos.body_size_limit.request.name
             apollo.qos.body_size_limit.request.status
             apollo.qos.body_size_limit.request.bytes
```

Response side has its own counter at
`apollo.qos.body_size_limit.response.requests` — request and response are
namespace elements, not a `direction` discriminator value. **Different
perspective → split.**

## Reviewer checklist

- [ ] **Tier 1**: every semconv name is sourced from the published registry
      (typed binding when one exists, otherwise the spec string), not
      hand-typed. No custom attributes under semconv namespaces.
- [ ] **Tier 2 name shape**: `apollo.<subsystem>.<noun>` — lowercase,
      snake_case within components, no `_total`, singular unless the unit is
      a count-noun, no name reuse.
- [ ] **Attribute keys namespaced** as `{object}.{property}`. Deeper when an
      attribute is specific to one signal.
- [ ] **Split-vs-share follows the decision flow**: new metric only when
      perspective, observable, or attribute schema differs.
- [ ] **`apollo.<subsystem>.<object>.name` discriminator** is supplied at
      construction and not user-configurable (no YAML or environment
      variables).
- [ ] **No graffiti on signals you don't own** — no custom attributes on
      semconv or third-party spans/metrics; emit your own instead.
- [ ] **Events vs logs**: per-request signals emit as events inside a span;
      lifecycle / admin signals emit as logs outside. `event.name` (when set)
      follows the same `apollo.*` or semconv shape; high-cardinality values
      are in attributes, not the body; severity is mapped accurately.
- [ ] **Plumbing**: one instrumentation scope per crate (via the shared
      helper); one recording site per metric; descriptions operator-facing.

## References

- [OTel semantic conventions index](https://opentelemetry.io/docs/specs/semconv/)
- [Naming (attributes and metrics)](https://opentelemetry.io/docs/specs/semconv/general/naming/)
- [UCUM unit codes](https://ucum.org/ucum)
