# apollo-platform-rs scope for Router 3

**Date:** 2026-04-30  
**Status:** Draft  
**Audience:** Engineering, Router WG  
**DRI:** Bryn Cooke

Companion to the [Router 3.0.0 Design PRD](https://apollographql.atlassian.net/wiki/spaces/Router/pages/2493251596/Router+3.0.0+Design+PRD). Characterises the apollo-platform-rs contribution to Router 3. Internal mechanics — does not feed the customer-facing migration guide.

---

## Key discussion items

Decisions that must be resolved before work can proceed.

### 1. Redis client library — primary blocker

The Router uses `fred` v10.1.0; `apollo-redis-client` uses the `redis` crate with `bb8`. These are incompatible libraries. The entire cache chain (RR-690 → RR-697) blocks on RR-779, and the operational metrics lost in the migration require explicit WG sign-off.

**Operational metrics lost:** Seven stable `apollo.router.cache.redis.*` metrics come from `fred`'s stats and event APIs. `bb8` has no equivalent — Views and wrapper layers cannot recover data that isn't emitted. This conflicts with the ~zero breakage budget for telemetry pipeline users.

### 2. Registry strategy — blocks ROUTER-1710

[RR-887](https://apollographql.atlassian.net/browse/RR-887) blocks ROUTER-1710. crates.io publishing requires every transitive dependency to have a released crates.io version — Apollo cannot unilaterally patch a vulnerable or stalled upstream crate without waiting for upstream. Cloudsmith allows vendoring over any crate at any depth immediately. See [Registry and publishing strategy](#registry-and-publishing-strategy----rr-887).

### 3. Cache metric identity — breaking change requiring WG sign-off

Migrating to `apollo-cache` introduces a structural metric change that Views cannot bridge: the Router's two separate histograms (`apollo.router.cache.hit.time`, `apollo.router.cache.miss.time`) cannot be derived from the platform's single `apollo.cache.lookup.duration` with a `cache.status` attribute. The WG must either sign off on the break or adopt a Router wrapper layer that preserves the existing metric names.

---

## Target capabilities

| Capability | Primary crate(s) | State |
|---|---|---|
| HTTP client | `apollo-http-client` | ✅ Shipped — feature work in flight |
| Redis | `apollo-redis-client` | ✅ M1 shipped — M2 scoped (21 pts) |
| Caching | `apollo-cache{,-memory,-redis}` | ⚙️ M1 scoped (13 pts) — implementation pending |
| Distributed rate limiting | `apollo-qos` | ⚙️ Scoped — implementation pending |
| Circuit breaking | `apollo-qos` | 📋 Scoped — implementation pending |

---

## HTTP client — `apollo-http-client`

`apollo-http-client` (v0.1.1) is production-ready: HTTP/1.1, HTTP/2, ALPN, TLS, connection pooling, Tower `Service` interface, OTel instrumentation.

Replacing the Router's inline `HttpClientService` requires completing [RR-649](https://apollographql.atlassian.net/browse/RR-649) (compression — currently missing from the platform client) and the following feature epics, all tracked against ROUTER-1710: [RR-793](https://apollographql.atlassian.net/browse/RR-793) TLS, [RR-801](https://apollographql.atlassian.net/browse/RR-801) DNS, [RR-831](https://apollographql.atlassian.net/browse/RR-831) Unix sockets, [RR-832](https://apollographql.atlassian.net/browse/RR-832) proxy, [RR-848](https://apollographql.atlassian.net/browse/RR-848) TCP settings, [RR-863](https://apollographql.atlassian.net/browse/RR-863) SigV4 signing.

---

## Redis — `apollo-redis-client`

`apollo-redis-client` (v0.1.0) is production-ready: `bb8` connection pooling, single-server and Cluster support, OTel DB semconv instrumentation.

[RR-779](https://apollographql.atlassian.net/browse/RR-779) (21 pts) covers M2: Sentinel support ([RR-799](https://apollographql.atlassian.net/browse/RR-799)), missing config fields (`required_to_start`, exponential backoff reconnect, TCP user timeout), and assessment of recoverable operational metrics. Must complete before RR-697.

---

## Caching — `apollo-cache`

All caching crates are stubs. Caching is Tower-first — each strategy is a composable `ServiceBuilder` layer, keyed by hashing the entire request.

```rust
ServiceBuilder::new()
    .cache_in_memory(config.in_memory)
    .cache_redis(config.redis)
    .service(inner_service)
```

**M1** — [RR-690](https://apollographql.atlassian.net/browse/RR-690) (13 pts): in-memory LRU layer ([RR-692](https://apollographql.atlassian.net/browse/RR-692)), Redis layer with TTL/namespacing/TTL-reset ([RR-693](https://apollographql.atlassian.net/browse/RR-693)), shared config ([RR-691](https://apollographql.atlassian.net/browse/RR-691)).

**M2** — [RR-697](https://apollographql.atlassian.net/browse/RR-697): Router integration (query planner, query parser) and request deduplication ([RR-714](https://apollographql.atlassian.net/browse/RR-714)). Blocked by RR-690 and RR-779.

Entity caching (multi-key lookups) is out of scope for the Tower layer — the Router uses `apollo-redis-client` directly for that.

---

## Distributed rate limiting — `apollo-qos` M2

`apollo-qos` (v0.3.1) has in-process rate limiting via `governor`. [RR-748](https://apollographql.atlassian.net/browse/RR-748) adds distributed rate limiting backed by Redis.

When Redis is configured, `on_unavailable` is required — no default, because the correct value is use-case-dependent:

- **`allow`** — pass requests through during a Redis outage. For fairness/billing contexts.
- **`deny`** — reject with HTTP 429 while Redis is unreachable. For abuse prevention/security contexts.

Per-instance in-memory fallback is not offered: with N instances each enforcing the limit independently, effective throughput becomes N × limit during an outage.

[RR-750](https://apollographql.atlassian.net/browse/RR-750) implements the `on_unavailable` policy; [RR-762](https://apollographql.atlassian.net/browse/RR-762) covers the full configuration schema.

---

## Circuit breaking — `apollo-qos`

[RR-739](https://apollographql.atlassian.net/browse/RR-739) adds a `CircuitBreakerLayer` to `apollo-qos`. Three-state machine (Closed → Open → Half-open), independent of `QosConfig`, applicable to any Tower service. OTel metrics expose state transitions.

Open questions: error classification (5xx only vs. connection errors vs. timeouts), threshold semantics (count-based vs. time-based), and sensible defaults for subgraph calls.

---

## Instrumentation naming — [RR-825](https://apollographql.atlassian.net/browse/RR-825)

`apollo-qos` emits `apollo.platform.qos.*` with a `limit.name` attribute, deviating from the settled convention (`apollo.<subsystem>.<noun>` with bare `name`). RR-825 renames these. Breaking for any consumer scraping `apollo.platform.qos.*`; does not affect the Router's published telemetry namespace.

---

## Registry and publishing strategy — [RR-887](https://apollographql.atlassian.net/browse/RR-887)

Decision required before ROUTER-1710. crates.io publishing pins the entire transitive dependency tree to released versions — Apollo cannot unilaterally patch a vulnerable upstream crate. Cloudsmith allows vendoring over any crate at any depth immediately.

| | Option A | Option B | Option C |
|---|---|---|---|
| **Platform libs registry** | crates.io | Cloudsmith | crates.io |
| **Router registry** | crates.io | not on crates.io | not on crates.io |
| **No auth needed for consumers** | ✓ | ✗ | ✓ |
| **Platform libs can vendor transitive deps** | ✗ | ✓ | ✗ |
| **Router can vendor transitive deps** | ✗ | ✓ | ✓ |

**Recommendation:** Option B. Full vendoring freedom at every level is a meaningful security property for production-critical infrastructure. Cloudsmith access friction is bounded and operationally manageable. Option C is the fallback if external discoverability is a hard requirement, accepting that platform library transitive deps remain pinned to crates.io releases.

---

## Router 3 constraints

### Cache metric identity

The Router emits stable `apollo.router.cache.*` metrics. The platform library plans `apollo.cache.lookup.duration` — a different structure. Views can handle simple renames but cannot split the single platform metric into the Router's separate `hit.time` and `miss.time` histograms.

> **Breaking change — feeds migration guide.** Requires WG sign-off. Simplest resolution: Router wrapper layer that re-emits `apollo.router.cache.*` from the platform caching layer, requiring no platform API changes.

The `experimental.apollo.router.cache.redis.*` metrics are candidates for removal under the PRD's experimental-graduation provisions.

### Redis operational metrics

Seven stable `apollo.router.cache.redis.*` metrics come from `fred`'s event and stats APIs and have no equivalent in `bb8`:

`apollo.router.cache.redis.errors`, `.unresponsive`, `.reconnection`, `.clients`, `.command_queue_length`, `.commands_executed`, `.redelivery_count`

> **Breaking change — feeds migration guide.** RR-779 M2 assesses which can be recovered via `redis` crate connection lifecycle hooks; the remainder are documented as lost. Requires WG sign-off.

### Rate limiting and circuit breaking

Neither exists in the Router today — purely additive. Can ship as opt-in additions in 3.MINOR.

---

## Delivery order

```mermaid
flowchart TD
    RR779["RR-779\napollo-redis-client M2"]

    RR692["RR-692\napollo-cache-memory"]
    RR693["RR-693\napollo-cache-redis"]
    RR691["RR-691\nShared cache config"]
    RR690["RR-690\napollo-cache M1"]

    RR714["RR-714\nRequest deduplication"]
    RR697["RR-697\napollo-cache M2\n(Router integration)"]

    COMPRESSION["RR-649\napollo-compression"]
    RR793["RR-793 TLS"]
    RR801["RR-801 DNS"]
    RR831["RR-831 Unix sockets"]
    RR832["RR-832 Proxy"]
    RR848["RR-848 TCP settings"]
    RR863["RR-863 SigV4 signing"]
    HTTP["apollo-http-client features\n(ROUTER-1710)"]

    RR750["RR-750\non_unavailable policy"]
    RR762["RR-762\nDist. rate limit config"]
    RR748["RR-748\napollo-qos distributed\nrate limiting"]

    RR739["RR-739\napollo-qos\ncircuit breaking"]

    RR825["RR-825\nInstrumentation naming"]

    RR692 --> RR691
    RR693 --> RR691
    RR691 --> RR690
    RR779 --> RR697
    RR690 --> RR697
    RR697 --> RR714

    COMPRESSION --> HTTP
    RR793 --> HTTP
    RR801 --> HTTP
    RR831 --> HTTP
    RR832 --> HTTP
    RR848 --> HTTP
    RR863 --> HTTP

    RR750 --> RR762
    RR762 --> RR748

    RR697 --> ROUTER3["Router 3 cutover"]
    HTTP --> ROUTER3
    RR825 --> ROUTER3

    RR739 --> MINOR["3.MINOR\n(additive)"]
    RR748 --> MINOR
```
