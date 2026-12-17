# apollo-redis-client: positioning on fred vs redis-rs

## Position

`apollo-redis-client` is built on `redis-rs` with `bb8` pooling. It does not, and will not, abstract over alternative Redis client libraries. There is no trait or feature flag that lets a caller swap `redis-rs` for `fred` (or any other client) at runtime or compile time.

The platform commits to a single Redis client with a single API, a single configuration schema, and a single instrumentation surface.

## Why we are switching from fred

`redis-rs` is the maintained Redis client for the Rust ecosystem. It has the broadest user base, the most active maintenance, and is the default choice for new Rust services that talk to Redis. Aligning the platform on `redis-rs` is long-term risk reduction: we depend on the library that the rest of the ecosystem also depends on, with the bug reports, fixes, and feature work that follow from that.

Concrete maintenance signals (as of 2026-05-07):

| Project | Last commit | Contributors | GitHub stars |
| --- | --- | --- | --- |
| [`redis-rs/redis-rs`](https://github.com/redis-rs/redis-rs) | within the past week | ~252 | ~4,200 |
| [`aembke/fred.rs`](https://github.com/aembke/fred.rs) | 2025-02-27 (over a year stale) | ~36 | ~525 |

Stars and contributor counts are not the whole story, but they corroborate the qualitative point: `redis-rs` has the contributor base and ongoing investment that make it the safer long-term dependency for the platform.

The maintenance gap also creates supply-chain exposure. `fred`'s direct dependencies include several security-sensitive crates — `rustls`, `native-tls`, `rustls-native-certs`, `tokio-rustls`, `tokio-native-tls`, `hickory-resolver`, `trust-dns-resolver`, `sha-1` and `nom` among them — which receive CVE advisories from time to time. While `fred` is actively maintained, those CVEs are addressed through routine version bumps. While it is not, every dependency CVE becomes a choice between forking `fred`, staying on a vulnerable version, or carrying a private patch. `fred` also depends on two parallel TLS stacks and two parallel DNS resolvers (one of which, `trust-dns-resolver`, has itself been superseded), which doubles the surface to track.

`fred` was a reasonable choice when the Router originally adopted it. It is no longer the lower-risk option going forward.

## Risks

The risks of the switch are confined to the transition. We are not concerned about the destination.

- **Behavioural divergence across the deployment matrix.** Redis is a large protocol. The core specification has over 240 commands across strings, lists, hashes, sets, sorted sets, streams, pub/sub, scripting, transactions, geospatial, hyperloglog, server administration, cluster management and connection control. Redis modules (RediSearch, RedisJSON, RedisTimeSeries, RedisBloom, and others) add several hundred more. Each command has to work across multiple connection modes — single-server, cluster, sentinel, with and without TLS, with and without authentication, against a primary or against replicas. Two production-quality clients implementing the same protocol over this surface will accumulate behavioural differences in error mapping, retry behaviour, failover handling and connection state reporting. Some will only surface under load or under failure modes that are hard to reproduce in tests.
- **Operational metric loss.** `fred` is structured around an internal command queue and an explicit reconnection state machine, and it exposes signals from both. The Router's stable `apollo.router.cache.redis.*` metrics depend on those signals. `redis-rs` does not have an equivalent command queue, and `bb8` does not expose every connection-lifecycle event that `fred` does. Some of these metrics will be reproducible on the new stack with effort; some may not be reproducible at all. See *What still needs to be done* below.
- **Migration-period regressions.** Even with feature parity tested, the first time `apollo-redis-client` runs against a customer's Redis deployment in production may surface issues that test environments did not. This is intrinsic to swapping a load-bearing dependency.

These risks are mitigated, not eliminated, by:

- Regression tests for the failure modes that have bitten us before ([**RR-800**](https://apollographql.atlassian.net/browse/RR-800)).
- A phased rollout in the Router (see *The Router's path forward*) that lets operators opt in gradually and lets us flip the default back if a regression appears.
- Treating any irrecoverable operational metric as a named breaking change in the Router 3.0 migration guide.

## The cost of an abstraction we rejected

The recurring suggestion is to hide the underlying client behind a trait inside `apollo-redis-client`, so callers depend on the trait and the concrete client can be swapped later. We considered this and rejected it. The costs:

- **Lowest-common-denominator API.** The trait can only expose operations both clients support, with semantics both clients agree on. Anything either client does better than the other becomes inaccessible.
- **Dual test matrix.** Every behaviour we care about has to be tested against every backend. The matrix grows with every connection mode and every failure scenario.
- **Divergent failure modes.** Errors, timeouts, retries and reconnection do not align across clients. The trait either papers over the differences (hiding information operators need) or surfaces them (and callers end up branching on the backend anyway).
- **Doubled maintenance burden.** Two backends means two sets of bugs, two upgrade paths, two security tracks, and two sets of dependency updates — for a library that is meant to be a thin layer.
- **Operational signals do not generalise.** Each client exposes its own connection lifecycle hooks, its own pool internals, its own state. Building OTel instrumentation that works identically across both means either capturing the intersection (losing fidelity) or implementing each backend separately (defeating the abstraction).

## The benefits of committing to one client

Committing to `redis-rs` unlocks work that an abstraction would block:

- **Full feature access.** TLS configuration, Sentinel support, cluster topology hooks, custom routing strategies — `redis-rs`'s full surface is available to the platform without trait gymnastics.
- **One instrumentation surface.** OTel spans, metrics and attributes are wired to `redis-rs`'s connection lifecycle directly. There is one set of metric names, one set of attributes, and one place to reason about telemetry behaviour.
- **One configuration schema.** Operators see one set of fields with one set of semantics. There is no "this option only applies if you compiled with backend X."

## The Router's path forward

The Router's existing `fred`-based client is being replaced by `apollo-redis-client`. The replacement is staged:

1. The Router introduces a narrow, router-shaped trait covering only the Redis operations its cache layer actually performs.
2. The trait has two implementations during the transition: the existing `fred`-backed client, and an `apollo-redis-client`-backed client.
3. A configuration option lets operators opt into `apollo-redis-client` while `fred` remains the default.
4. Once `apollo-redis-client` closes the M2 gaps and we have operational confidence, the default flips.
5. `fred` is removed.

This abstraction lives in the Router, not in `apollo-redis-client`, for three reasons:

- Only the Router knows which Redis operations it performs, so only the Router can scope the trait correctly.
- Only the Router exposes operator-facing configuration, so the opt-in flag belongs there.
- Once `fred` is gone, the trait is a router-internal seam between the cache layer and its client. It is not a general-purpose swap point and it does not need to support arbitrary future clients.

The same trait would have been the wrong shape inside `apollo-redis-client`: too narrow for a general-purpose Redis library, and oriented around one consumer's needs.

### What still needs to be done

The migration is not a steady-state condition. Defaults do not flip until this work is complete.

**Feature parity.** Sentinel support ([**RR-799**](https://apollographql.atlassian.net/browse/RR-799)), custom TLS and mTLS ([**RR-798**](https://apollographql.atlassian.net/browse/RR-798)), and the separation of connection vs. pool acquire timeout ([**RR-657**](https://apollographql.atlassian.net/browse/RR-657)) are all tracked. The remaining M2 gaps are tracked in the [**RR-779**](https://apollographql.atlassian.net/browse/RR-779) epic. None of these is a "loss" — they are work in flight.

**Operational metric recovery.** This is the one part of the transition that is genuinely lossy. Migrating off `fred` removes a set of stable `apollo.router.cache.redis.*` metrics that operators rely on:

- `apollo.router.cache.redis.errors`
- `apollo.router.cache.redis.unresponsive`
- `apollo.router.cache.redis.reconnection`
- `apollo.router.cache.redis.clients`
- `apollo.router.cache.redis.command_queue_length`
- `apollo.router.cache.redis.commands_executed`
- `apollo.router.cache.redis.redelivery_count`

[**RR-779**](https://apollographql.atlassian.net/browse/RR-779) tracks which of these can be recovered. Some are likely reproducible from the signals `redis-rs` and `bb8` already expose — connection-create events, pool-state transitions, and command timing all map naturally. Others may not be reproducible at all: `fred`'s internal command queue, for example, has no counterpart in `redis-rs` (which does not queue commands the same way), and not every `fred` connection-lifecycle event has an equivalent `bb8` callback. Equivalents will be implemented where the underlying stack exposes the necessary signal. Anything that cannot be recovered will be documented as a breaking change in the Router 3.0 migration guide.

**Behavioural validation across the full deployment matrix.** Before the Router default flips, `apollo-redis-client` must be exercised against every Redis deployment topology and configuration that the Router's `fred`-based client is tested against today: single-server, Redis Cluster, Sentinel, with and without TLS, with and without authentication, and across primary, replica and round-robin routing strategies. The new implementation's test coverage cannot be narrower than what `fred` currently provides.

[**RR-800**](https://apollographql.atlassian.net/browse/RR-800) is the regression-test ticket that pins down the specific failure modes already seen in production. It is necessary but not sufficient: the broader matrix coverage above is the prerequisite for flipping defaults.

If a gap is found that does not have a tracking ticket, file one against [**RR-779**](https://apollographql.atlassian.net/browse/RR-779).

## When to revisit this decision

This document records a decision, not a permanent verdict. Revisit it if:

- An operator requirement appears that `redis-rs` cannot meet and that cannot be addressed by upstream contribution within an acceptable timeframe.
- A sustained reliability problem in production traces specifically to `redis-rs` rather than to operator configuration, network conditions, or our own integration.
- The Rust ecosystem shifts such that `redis-rs` is no longer the maintained default.

Revisiting means re-evaluating whether to contribute upstream, fork, or switch client. It does not automatically mean reintroducing a swap-in abstraction inside `apollo-redis-client`; the costs above still apply.
