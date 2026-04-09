# Circuit Breaker Design

**Date:** 2026-04-09
**Crate:** `apollo-qos`

## Problem

When a downstream service is unavailable, callers should fail fast rather than continuing to send requests that will time out or error. A circuit breaker tracks downstream failures and, once a threshold is crossed, opens the circuit — rejecting all requests immediately for a backoff period, then probing for recovery.

## Scope

A new `CircuitBreakerLayer<P, D, R>` Tower middleware in `apollo-qos`, following the same Layer/Service/metrics patterns as `ConcurrencyLimitLayer` and `RateLimitLayer`.

Two construction paths are provided:
- `CircuitBreakerLayer::new(...)` — full generic API for custom strategy implementations
- `CircuitBreakerLayer::from_config(...)` — YAML-driven construction using `CircuitBreakerConfig`

## Core Traits

Three public traits form the interface:

```rust
/// Decides when a closed circuit should open.
pub trait DetectionStrategy: Send + Sync + 'static {
    fn record_success(&self);
    fn record_failure(&self);
    fn should_open(&self) -> bool;
    fn reset(&self);
}

/// Decides when a half-open circuit should fully close.
pub trait RecoveryStrategy: Send + Sync + 'static {
    fn record_success(&self);
    fn record_failure(&self);
    fn should_close(&self) -> bool;
    fn reset(&self);
}

/// Classifies a service result as a success or failure.
pub trait FailurePredicate<Res, Err>: Send + Sync + 'static {
    fn is_failure(&self, result: &Result<Res, Err>) -> bool;
}
```

`DetectionStrategy` and `RecoveryStrategy` use interior mutability (atomics or similar) — all methods take `&self`. This keeps the outer state machine lock lean: it only serialises phase transitions, not per-request counters.

## State Machine

```mermaid
stateDiagram-v2
    [*] --> Closed
    Closed --> Open : should_open()
    Open --> HalfOpen : backoff elapsed
    HalfOpen --> Closed : should_close()
    HalfOpen --> Open : probe fails
```

Shared state behind `Arc`:

```rust
struct CircuitBreakerShared<D, R> {
    phase: Mutex<CircuitPhase>,
    detection: D,
    recovery: R,
    backoff: Duration,
    name: Arc<str>,
}

enum CircuitPhase {
    Closed,
    Open { until: Instant },
    HalfOpen,
}
```

**Per-request behaviour:**

- **Closed:** call inner service → feed result to `DetectionStrategy` → if `should_open()`, transition to `Open { until: now + backoff }`
- **Open:** if `until` has elapsed, transition to `HalfOpen` and let the request through as a probe; otherwise reject with 503
- **HalfOpen:** let all requests through; feed results to `RecoveryStrategy` → if `should_close()`, transition to `Closed` and call `detection.reset()` + `recovery.reset()`; on any failure, transition back to `Open { until: now + backoff }` and call `recovery.reset()`

Multiple in-flight requests are allowed in `HalfOpen`. The first failure re-opens the circuit.

## Layer Architecture

```rust
pub struct CircuitBreakerLayer<P, D, R> {
    shared: Arc<CircuitBreakerShared<D, R>>,
    predicate: P,
}

impl<P, D, R> CircuitBreakerLayer<P, D, R>
where
    D: DetectionStrategy,
    R: RecoveryStrategy,
{
    pub fn new(
        name: impl Into<Arc<str>>,
        backoff: Duration,
        predicate: P,
        detection: D,
        recovery: R,
    ) -> Self;
}
```

`CircuitBreakerLayer` is `Clone` — cloning shares the same `Arc` so all instances observe the same circuit state. The predicate is cloned per service instance; it is stateless and read-only.

## Configuration

`CircuitBreakerConfig` covers all built-in strategies and is deserializable via `apollo_configuration`. `DetectionConfig` and `RecoveryConfig` are enums that double as strategy implementations — they implement `DetectionStrategy` and `RecoveryStrategy` directly, so no conversion or wrapper types are needed.

```rust
use apollo_configuration::{configuration, types::Duration};

#[configuration]
pub struct CircuitBreakerConfig {
    #[config(required)]
    pub backoff: Duration,
    #[config(required)]
    pub detection: DetectionConfig,
    #[config(required)]
    pub recovery: RecoveryConfig,
}

// Enums derive Deserialize + JsonSchema directly (apollo_configuration's #[configuration]
// macro targets structs; enum variants compose into it via serde + schemars derives).
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum DetectionConfig {
    Consecutive { threshold: u32 },
    RateBased { window: Duration, min_requests: u32, error_rate: f64 },
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RecoveryConfig {
    SingleProbe,
    ConsecutiveSuccesses { required: u32 },
}
```

Both enums implement `DetectionStrategy` and `RecoveryStrategy` respectively by delegating to the inner strategy logic. `CircuitBreakerLayer` gains a `from_config` constructor:

```rust
impl<P> CircuitBreakerLayer<P, DetectionConfig, RecoveryConfig> {
    pub fn from_config(
        name: impl Into<Arc<str>>,
        config: CircuitBreakerConfig,
        predicate: P,
    ) -> Self;
}
```

Example YAML:

```yaml
backoff: 30s
detection:
  kind: consecutive
  threshold: 5
recovery:
  kind: single_probe
```

```yaml
backoff: 30s
detection:
  kind: rate_based
  window: 10s
  min_requests: 10
  error_rate: 0.5
recovery:
  kind: consecutive_successes
  required: 3
```

The failure predicate is always code-configured — it cannot be expressed in YAML since it contains logic. `CircuitBreakerConfig` does not integrate into the existing `QosConfig` because the circuit breaker protects outbound calls to downstream services, while `QosConfig` covers inbound request protection.

## Built-in Implementations

### Detection strategies

| Type | Behaviour |
|---|---|
| `ConsecutiveFailures { threshold: u32 }` | Opens after N consecutive failures; resets to zero on any success |
| `RateBasedDetection { window: Duration, min_requests: u32, error_rate: f64 }` | Sliding window via ring buffer of request timestamps; opens when error rate exceeds threshold, provided at least `min_requests` have been seen in the window |

### Recovery strategies

| Type | Behaviour |
|---|---|
| `SingleProbe` | Closes on the first successful probe; any failure reopens |
| `ConsecutiveSuccesses { required: u32 }` | Requires N consecutive successes in half-open before closing |

### Failure predicates

| Type | Behaviour |
|---|---|
| `HttpServerError` | HTTP 5xx response → failure; 2xx/3xx/4xx responses and `Err(_)` (transport errors) → success |
| `AnyError` | `Err(_)` → failure; successful responses regardless of status → success |
| `HttpServerErrorOrTransportError` | HTTP 5xx or `Err(_)` → failure (most common HTTP use case) |

Users can implement `FailurePredicate` for custom classification logic.

## Metrics

Reuses existing `apollo.platform.qos` metric conventions.

**Request counter** — `apollo.platform.qos.limits.requests`

| Attribute | Values |
|---|---|
| `limit.kind` | `"circuit_breaker"` |
| `limit.name` | user-provided name |
| `limit.status` | `"accepted"` or `"rejected"` |

**Transition counter** — `apollo.platform.qos.circuit_breaker.transitions`

Useful for detecting thrashing (rapid open/close cycles).

| Attribute | Values |
|---|---|
| `limit.name` | user-provided name |
| `transition` | `"closed_to_open"`, `"open_to_half_open"`, `"half_open_to_closed"`, `"half_open_to_open"` |

**State gauge** — `apollo.platform.qos.circuit_breaker.state` (observable gauge)

Registered as an OTel observable gauge via a callback that holds a weak reference to `Arc<Mutex<CircuitPhase>>`. On each SDK collection cycle the callback emits one observation per state, setting the current phase to `1` and the others to `0`. All three series are always reported, so no series goes stale.

| Attribute | Values |
|---|---|
| `limit.name` | user-provided name |
| `state` | `"closed"`, `"open"`, `"half_open"` |

Example at collection time when the circuit is open:

```
circuit_breaker.state{name="payments", state="closed"}   0
circuit_breaker.state{name="payments", state="open"}     1
circuit_breaker.state{name="payments", state="half_open"} 0
```

Enables alerting on current circuit health (e.g. `state="open" == 1` for 5 minutes) and dashboard visualisation of phase over time.

## Error Handling

One new `QosError` variant:

```rust
QosError::CircuitOpen  // HTTP 503, error code "qos::circuit_open"
```

Returns a 503 with the standard `apollo_errors` JSON body. No `Retry-After` header — the backoff duration is an internal detail and the caller cannot know when a half-open probe will succeed.

## Testing

Tests follow the existing style: `tower-test` mocks, `tokio` async, arrange-act-assert.

- **State transitions:** closed→open on threshold, open rejects before backoff expires, open→half-open after backoff, half-open→closed on recovery, half-open→open on probe failure
- **ConsecutiveFailures:** resets on success, opens exactly at threshold
- **RateBasedDetection:** sliding window expires, minimum request count gate, error rate boundary
- **SingleProbe:** closes on first success, reopens on failure
- **ConsecutiveSuccesses:** requires full count, resets on failure mid-count
- **Predicates:** `HttpServerError` passes 4xx and errors, rejects 5xx; `AnyError` passes responses; custom predicate wired correctly
- **Shared state:** two cloned layers both observe state transitions made by the other
- **Metrics:** request counters and transition counters recorded at the right moments