# apollo-platform-rs scope for Router 3

**Date:** 2026-04-30  
**Status:** Draft  
**Audience:** Engineering, Router WG  
**DRI:** Bryn Cooke

Companion to the [Router 3.0.0 Design PRD](https://apollographql.atlassian.net/wiki/spaces/Router/pages/2493251596/Router+3.0.0+Design+PRD). This document characterises the apollo-platform-rs contribution to Router 3: what is ready, what is in flight, and what gaps remain. This is internal mechanics; it does not feed the customer-facing migration guide.

---

## Key discussion items

These are the decisions and gaps that must be resolved before Router 3 work can proceed. Ordered by urgency.

### 1. Redis client library — the primary blocker

The Router uses `fred` v10.1.0; `apollo-redis-client` uses the `redis` crate with `bb8`. **These are incompatible libraries.** The entire cache M1 → M2 → Router integration chain (RR-690 → RR-697) blocks on RR-779 (redis M2), and RR-779 cannot be scoped until the WG decides how to handle the library mismatch.

**Operational metrics lost:** Seven stable `apollo.router.cache.redis.*` metrics (errors, unresponsive, reconnection, clients, command queue length, commands executed, redelivery count) come from `fred`'s stats and event APIs. `bb8` has no equivalent. These metrics are simply gone — Views and wrapper layers cannot recover data that isn't emitted. This is a breaking change for telemetry pipeline users and requires WG sign-off.

**Nothing on the cache critical path can be scoped until the library question is resolved.** See [Redis client library](#redis-client-library----fred-vs-redis-crate) and [Redis operational metrics](#redis-operational-metrics----breaking-change) for the full details.

### 2. Registry strategy — decision required before ROUTER-1710

[RR-887](https://apollographql.atlassian.net/browse/RR-887) blocks ROUTER-1710. The team must choose between three publishing strategies before that work starts, because the choice determines the vendoring model for the entire platform library dependency chain.

The key trade-off is **vendoring freedom vs. discoverability**. crates.io publishing requires every transitive dependency to have a released crates.io version — Apollo cannot unilaterally patch a vulnerable or stalled upstream crate (e.g. saphyr) while published crates are on crates.io. Cloudsmith allows vendoring over any crate at any depth immediately, without waiting for an upstream release. See [Registry and publishing strategy](#registry-and-publishing-strategy----rr-887) for the full option analysis.

### 3. Cache metric identity — breaking change requiring WG sign-off

Migrating to `apollo-cache` introduces a structural metric change that cannot be papered over with OTel Views: the Router's two separate histograms (`apollo.router.cache.hit.time`, `apollo.router.cache.miss.time`) cannot be derived from the platform's single `apollo.cache.lookup.duration` metric with a `cache.status` attribute. This is a **breaking change for telemetry pipeline users** and conflicts with the PRD's ~zero breakage budget for that audience tier. The WG must either sign off on the break (with migration guide callout) or adopt a Router wrapper layer that preserves the existing metric names.


---

## Target capabilities

Router 3 depends on five capability areas from this library:

| Capability | Primary crate(s) | State |
|---|---|---|
| HTTP client | `apollo-http-client` | ✅ Shipped — feature work in flight |
| Redis | `apollo-redis-client` | ✅ M1 shipped — M2 scoped |
| Caching | `apollo-cache{,-memory,-redis}` | ⚙️ M1 scoped — implementation pending |
| Distributed rate limiting | `apollo-qos` | ⚙️ Scoped — implementation pending |
| Circuit breaking | `apollo-qos` | 📋 Scoped — implementation pending |

---

## HTTP client — `apollo-http-client`

### Current state

`apollo-http-client` (v0.1.1) is production-ready and published. It provides:

- HTTP/1.1, HTTP/2, and ALPN protocol negotiation
- TLS via rustls with native certificate roots
- Connection pooling (per-host for HTTP/1.1; single persistent connection for HTTP/2)
- Tower `Service` interface, composable with `ServiceBuilder`
- OTel instrumentation following semantic conventions (`http.client.*` metrics and spans)

### Work in flight

The following epics complete the HTTP client surface required for Router 3 to replace its inline `HttpClientService`. All block or relate to **ROUTER-1710**.

| Epic | Summary | Status |
|---|---|---|
| [RR-793](https://apollographql.atlassian.net/browse/RR-793) | TLS configuration | Backlog |
| [RR-801](https://apollographql.atlassian.net/browse/RR-801) | DNS resolution | Backlog |
| [RR-831](https://apollographql.atlassian.net/browse/RR-831) | Unix socket support | Backlog |
| [RR-832](https://apollographql.atlassian.net/browse/RR-832) | HTTP proxy support | Backlog |
| [RR-848](https://apollographql.atlassian.net/browse/RR-848) | TCP connection settings (nodelay, keepalive) | Backlog |
| [RR-863](https://apollographql.atlassian.net/browse/RR-863) | AWS SigV4 request signing | Backlog |

Sequencing across these epics is tracked on ROUTER-1710.

### Compression — `apollo-compression` (unblocks ROUTER-1710)

The Router's `HttpClientService` has compression built in: every connection is wrapped with `tower_http::decompression::DecompressionLayer` for response decompression, and the service handles request encoding via an internal `Compression` enum (Gzip, Deflate, Brotli, Identity).

`apollo-http-client` has no compression support today. **ROUTER-1710 cannot land until [RR-649](https://apollographql.atlassian.net/browse/RR-649) is complete** — it delivers `DecompressionLayer` and `CompressionLayer` as Tower middleware so the Router can compose them alongside `apollo-http-client` in the same way it does today. RR-649 is in Backlog and must be sequenced ahead of the HTTP client feature epics.

---

## Redis — `apollo-redis-client`

### Current state

`apollo-redis-client` (v0.1.0) is production-ready and published. It provides:

- Connection pooling via `bb8`
- Single-server and Redis Cluster support
- Read routing strategies for clusters: Primary, RandomReplica, RoundRobin
- OTel instrumentation: pool metrics, operation duration, spans following DB semantic conventions

### Work in flight

| Epic | Summary | Status |
|---|---|---|
| [RR-779](https://apollographql.atlassian.net/browse/RR-779) | apollo-redis-client M2 | Backlog |

M2 is scoped and includes [RR-799](https://apollographql.atlassian.net/browse/RR-799) for Redis Sentinel support (using `redis-rs`'s built-in `SentinelClient`) and additional config fields and metric recovery work. It must complete before the cache M2 integration epic (RR-697) can start. **See Router 3 constraints below** — M2 must also address the operational metrics lost when migrating from `fred`.

---

## Caching — `apollo-cache`

### Current state

All caching crates (`apollo-cache`, `apollo-cache-memory`, `apollo-cache-redis`) are stubs — empty module declarations, no implementation.

### Design

Caching is Tower-first: each strategy is a Tower layer composable via `ServiceBuilder`. The cache key is derived by hashing the entire request, which guarantees the key captures everything the inner service can access. Request types must implement `Hash`; response types must be `Clone` (in-memory) or `serde::{Serialize, Deserialize}` (Redis).

```rust
ServiceBuilder::new()
    .cache_in_memory(config.in_memory)
    .cache_redis(config.redis)
    .service(inner_service)
```

### M1 — [RR-690](https://apollographql.atlassian.net/browse/RR-690): tower-first multi-tier caching (target: 2026-05-04)

| Issue | Summary | Points | Status |
|---|---|---|---|
| [RR-692](https://apollographql.atlassian.net/browse/RR-692) | In-memory cache Tower layer (moka, LRU, configurable entry limit) | 5 | To Triage |
| [RR-693](https://apollographql.atlassian.net/browse/RR-693) | Redis cache Tower layer (TTL, namespacing, LRU-style TTL reset) | 5 | To Triage |
| [RR-691](https://apollographql.atlassian.net/browse/RR-691) | Shared cache configuration + `.cache_everywhere()` composite | 3 | To Triage |

Sub-tasks within RR-692 and RR-693 cover OTel spans and metrics (hit/miss), three-level key namespacing (`$configNamespace:$cacheName:$keyPrefix:$key`), and configurable TTL-reset-on-read.

### M2 — [RR-697](https://apollographql.atlassian.net/browse/RR-697): Router integration (target: 2026-05-27)

Blocked by RR-690, RR-691, and RR-779.

| Issue | Summary | Points | Status |
|---|---|---|---|
| [RR-714](https://apollographql.atlassian.net/browse/RR-714) | Deduplicate concurrent requests for the same cache key | 5 | To Triage |

This epic wires the caching layers into the Router's query planner and query parser pipelines. The deduplication layer prevents thundering-herd on cold cache or after startup by collapsing concurrent identical requests into a single inner-service call, fanning the response out to all waiting callers.

### Open questions

- **Response caching with multi-key lookups** (entity caching in the Router) is out of scope for the Tower layer design — the Router should use `apollo-redis-client` directly for that.
- **Cache key responsibility**: application developers must include version/config identifiers in the key prefix. The API should surface this obligation clearly in documentation and examples.

---

## Distributed rate limiting — `apollo-qos` M2

### Current state

`apollo-qos` (v0.3.1) has production-ready in-process rate limiting using `governor` (token-bucket). Rate limit state is per-instance — not shared across replicas.

### Work in flight — [RR-748](https://apollographql.atlassian.net/browse/RR-748)

Distributed rate limiting stores per-client counters in Redis so limits apply uniformly across all instances of a service. Concurrency limiting is not affected — it protects a single instance and does not benefit from distributed state.

| Issue | Summary | Status |
|---|---|---|
| [RR-750](https://apollographql.atlassian.net/browse/RR-750) | Spike: what to do when Redis is configured but unreachable | To Triage |
| [RR-762](https://apollographql.atlassian.net/browse/RR-762) | Configuration for distributed rate limiting (blocked by RR-750) | To Triage |

### Redis-down fallback — `on_unavailable`

When Redis is configured, operators must explicitly set `on_unavailable` — there is no default, because the correct value is use-case-dependent and a silent default would misconfigure one class of deployment:

- **`allow`** — pass requests through without rate limiting during a Redis outage. Correct for fairness and billing contexts where availability matters more than enforcement.
- **`deny`** — reject requests with HTTP 429 while Redis is unreachable. Correct for abuse prevention and security contexts where enforcement must not silently lapse.

Per-instance in-memory fallback is intentionally not offered. With N service instances each enforcing the configured limit independently, effective throughput during a Redis outage becomes N × limit — operators would believe rate limiting is active when it provides little protection.

---

## Circuit breaking — `apollo-qos`

### Current state

No circuit breaking implementation exists anywhere in the library.

### Work in flight — [RR-739](https://apollographql.atlassian.net/browse/RR-739)

Circuit breaking is scoped as a new Tower layer in `apollo-qos`, wrapping any Tower service and tracking call outcomes via a three-state machine:

- **Closed** — normal operation
- **Open** — fast-fail (< 1 ms, inner service not called) once the error rate exceeds a threshold
- **Half-open** — single probe request; closes on success, reopens on failure

`CircuitBreakerConfig` is independent of `QosConfig` — it composes separately and can be applied to any Tower service, not only to services already using rate limiting or concurrency limiting.

OTel metrics expose state transitions so operators can observe trips and recovery.

### Open questions

- **Error classification**: HTTP 5xx only? Connection errors? Timeouts? A configurable failure predicate?
- **Threshold semantics**: count-based sliding window vs. time-based error rate? What are defensible defaults for subgraph calls?
- **Scope**: the layer is generic Tower, but Router's primary use case is per-subgraph protection. Ensure the API composes naturally at that granularity.

---

## Instrumentation naming — [RR-825](https://apollographql.atlassian.net/browse/RR-825)

`apollo-qos` currently emits `apollo.platform.qos.*` metrics with a `limit.name` attribute, deviating from the settled convention:

- **Internal subsystems** (no published OTel semconv): `apollo.<subsystem>.<noun>` with a bare `name` attribute.
- **Published semconv subsystems** (HTTP, DB, RPC): follow semconv exactly.

RR-825 documents this convention and renames `apollo-qos` metrics accordingly. This is a **breaking change to metric identity for platform library consumers** — any service already scraping `apollo.platform.qos.*` will need to update dashboards and alerts.

**Guardrail note:** the PRD treats metric identity as inviolable for the Router's own published telemetry surface. That applies to the Router's metrics namespace, not to platform library metrics consumed by services that embed these crates. The two namespaces are distinct; this rename does not affect the Router's published telemetry.

---

## Registry and publishing strategy — [RR-887](https://apollographql.atlassian.net/browse/RR-887)

**Decision required before ROUTER-1710 can start.** All platform library crates are currently published to the private Cloudsmith registry (`apollographql-apollo-platform`). RR-887 decides whether — and how — they move to crates.io. The choice is irreversible in practice: once crates are on crates.io they cannot be unpublished.

### The vendoring constraint

Publishing to crates.io requires every transitive dependency to have a released crates.io version. This makes it impossible for Apollo to unilaterally patch a vulnerable or stalled upstream crate: the fix cannot be applied until the upstream maintainer releases to crates.io. With Cloudsmith, any crate at any depth in the dependency tree can be vendored over immediately — Apollo can patch and ship without waiting for upstream.

The saphyr fork is the current live example: it needed to be published as `apollo-saphyr` on crates.io precisely because of this constraint. Any future stalled or vulnerable transitive dependency will hit the same wall.

### Options

| | Option A | Option B | Option C |
|---|---|---|---|
| **Platform libs registry** | crates.io | Cloudsmith | crates.io |
| **Router registry** | crates.io | not on crates.io | not on crates.io |
| **No auth needed for consumers** | ✓ | ✗ | ✓ |
| **Platform libs can vendor transitive deps** | ✗ | ✓ | ✗ |
| **Router can vendor transitive deps** | ✗ | ✓ | ✓ |

**Option A — publish everything to crates.io:** Consumers need no private registry access. Vendoring is impossible at any level — a vulnerability in any transitive dependency of any platform crate is blocked until upstream ships a fix.

**Option B — keep everything on Cloudsmith:** Full vendoring freedom at every level. Apollo can patch any dependency immediately. Trade-offs: ongoing Cloudsmith bandwidth costs, access management overhead, credential friction for external consumers.

**Option C — platform libs on crates.io, router off crates.io:** Platform libs are publicly discoverable; the router regains vendoring freedom for its own deps. Does not solve the vendoring problem for platform library transitive deps — those are still pinned to crates.io releases. The saphyr problem recurs for any future stalled platform lib dependency.

### Recommendation

Option B preserves the most operational resilience. The ability to vendor over a faulty or vulnerable crate at any depth — without waiting for an upstream maintainer — is a meaningful security and reliability property, particularly for a production-critical piece of infrastructure. The Cloudsmith friction is real but bounded; credential management is a solved operational problem.

If external discoverability is a hard requirement, Option C is the next-best choice, with the explicit understanding that platform library transitive deps remain subject to the crates.io constraint.

---

## Router 3 constraints — what must land at 3.0

Router 3 migrates from the Router's bespoke implementations to these platform libraries. Inspecting the Router source reveals two hard constraints that affect what must be true at 3.0 cutover, not just eventually.

### Cache metric identity — inviolable guardrail

The Router currently emits the following stable `apollo.router.cache.*` metrics that operators and telemetry pipeline users depend on:

| Metric | Source |
|---|---|
| `apollo.router.cache.hit.time` | `cache/storage.rs` |
| `apollo.router.cache.miss.time` | `cache/storage.rs` |
| `apollo.router.cache.size` | `cache/storage.rs` |
| `apollo.router.cache.storage.estimated_size` | `cache/storage.rs` |
| `apollo.router.cache.redis.errors` | `cache/redis.rs` |
| `apollo.router.cache.redis.unresponsive` | `cache/redis.rs` |
| `apollo.router.cache.redis.reconnection` | `cache/redis.rs` |
| `apollo.router.cache.redis.clients` | `cache/metrics.rs` |
| `apollo.router.cache.redis.commands_executed` | `cache/metrics.rs` |
| `apollo.router.cache.redis.command_queue_length` | `cache/metrics.rs` |
| `apollo.router.cache.invalidation.keys` | `plugins/cache/invalidation.rs` |
| `apollo.router.cache.invalidation.duration` | `plugins/cache/invalidation.rs` |

The PRD guardrail states metric identity is inviolable. The platform library plans a single `apollo.cache.lookup.duration` histogram with a `cache.status` attribute (`hit`/`miss`). The Router currently has two separate histograms (`apollo.router.cache.hit.time` and `apollo.router.cache.miss.time`) plus additional size and Redis-specific gauges. When the Router migrates to `apollo-cache`, these existing metric names must be preserved.

Three approaches for WG decision:

1. **OTel Views** — configure Views in the Router's OTel SDK setup to rename platform metrics to their `apollo.router.cache.*` equivalents. No platform API change; no Router instrumentation change.
   - ✅ Simple renames: `apollo.cache.lookup.duration` → `apollo.router.cache.lookup.duration`
   - ❌ Cannot split one metric into two by attribute value — the platform's single `apollo.cache.lookup.duration` (with `cache.status=hit/miss`) cannot be mapped to the Router's two separate `apollo.router.cache.hit.time` and `apollo.router.cache.miss.time` histograms via a View
   - ❌ Cannot synthesise metrics the platform does not emit (size gauges, Redis-specific metrics)
2. **Router wrapper layer** — the Router's cache integration wraps `apollo-cache` with its own metrics layer that re-emits `apollo.router.cache.*`. Platform metrics are internal only. Sidesteps the Views limitation entirely; no platform API change required.
3. **Configurable metric namespace** — `apollo-cache` accepts a metric name prefix at construction time. The Router passes `apollo.router.cache` as its prefix. More flexible but adds API surface to the platform library; still does not resolve the hit/miss split.

**Recommendation:** Views are the right tool for straightforward renames (option 1), but the structural mismatch on `hit.time`/`miss.time` means the Router will also need either a wrapper layer or a redesign of the platform metric to match the Router's existing shape. WG decision required — the simplest path is option 2 (wrapper layer) which requires no platform API changes and preserves exact metric identity.

> **Breaking change — feeds migration guide.** If the Router adopts the platform's unified `apollo.cache.lookup.duration` metric directly (without a wrapper layer), the separate `apollo.router.cache.hit.time` and `apollo.router.cache.miss.time` histograms disappear. Telemetry pipeline users who have dashboards or alerts on those metric names will be broken. This cannot be bridged by Views. It must be explicitly called out in the 3.0 migration guide with instructions to update queries to filter `apollo.cache.lookup.duration` by `cache.status=hit/miss`. This is a known conflict with the ~zero breakage budget for telemetry pipeline users and requires explicit WG sign-off.

The `experimental.apollo.router.cache.redis.*` metrics are candidates for removal at 3.0 under the PRD's experimental-graduation provisions.

### Redis operational metrics — breaking change

The Router's stable `apollo.router.cache.redis.*` operational metrics come from `fred`'s event and stats APIs. They have no equivalent in `apollo-redis-client`, which emits OTel DB semconv metrics (`db.client.connection.*`, `db.client.operation.duration`) based on `bb8` pool state. When the Router migrates to `apollo-redis-client`, the following metrics are **lost entirely**:

| Lost metric | Source |
|---|---|
| `apollo.router.cache.redis.errors` | `fred` error events |
| `apollo.router.cache.redis.unresponsive` | `fred` unresponsive events |
| `apollo.router.cache.redis.reconnection` | `fred` reconnection events |
| `apollo.router.cache.redis.clients` | `fred` stats API |
| `apollo.router.cache.redis.command_queue_length` | `fred` stats API |
| `apollo.router.cache.redis.commands_executed` | `fred` stats API |
| `apollo.router.cache.redis.redelivery_count` | `fred` stats API |

Unlike the cache hit/miss rename, these cannot be bridged by Views or a wrapper layer — the underlying data simply does not exist in `bb8`. Operators who rely on these metrics for Redis health monitoring will lose them.

> **Breaking change — feeds migration guide.** Seven stable `apollo.router.cache.redis.*` metrics disappear on migration from `fred` to `apollo-redis-client`. `apollo-redis-client` M2 (RR-779) should be scoped to assess which of these can be recovered (e.g. reconnection/error counters may be feasible via the `redis` crate's connection lifecycle hooks), and the remainder must be called out in the 3.0 migration guide. Requires explicit WG sign-off as a conflict with the ~zero breakage budget for telemetry pipeline users.

### Redis client library — `fred` vs `redis` crate

The Router uses [`fred`](https://crates.io/crates/fred) v10.1.0. `apollo-redis-client` uses the [`redis`](https://crates.io/crates/redis) crate with `bb8` pooling. These are incompatible libraries with different connection semantics and configuration.

The Router's Redis config exposes fields and their platform status in M2:

| Router config field | Platform status |
|---|---|
| `urls: Vec<Url>` (cluster multi-URL) | Supported |
| `username` / `password` | Supported |
| `ttl` | In M1 scope |
| `namespace` | In M1 scope |
| `reset_ttl` | In M1 scope |
| `required_to_start` | In M2 scope (RR-779) |
| `pool_size` | Supported (bb8) |
| `timeout` | Supported |
| `tls` | In scope |
| `redis-sentinel://` scheme | In M2 scope ([RR-799](https://apollographql.atlassian.net/browse/RR-799)) |
| Exponential backoff reconnect | In M2 scope (RR-779) |
| TCP user timeout (Linux) | In M2 scope (RR-779) |

All config gaps are covered by RR-779 M2. RR-779 must complete before RR-697 can start.

### Rate limiting and circuit breaking — additive only

Rate limiting and circuit breaking do not exist in the Router today. Shipping them in Router 3 is purely additive — no operator breakage, no metric identity risk. They do not need to land at 3.0 cutover and can ship in 3.MINOR as opt-in additions.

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

    RR750["RR-750\nSpike: Redis-down fallback"]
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

