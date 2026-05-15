---
type: minor
description: add ReadinessSignal, LivenessSignal, and StartupLatch write handles
---

Introduces the public write-handle API for driving health indicator state:

- `ReadinessSignal` / `ReadinessIndicator` — create a pair with `ReadinessSignal::pair(name)` or `ReadinessSignal::pair_with_ttl(name, ttl)`. Call `report_unhealthy(reason)` to mark a component unhealthy (resets the TTL on every call) and `clear()` to recover immediately.
- `LivenessSignal` / `LivenessIndicator` — create a pair with `LivenessSignal::pair(name)`. Call `set_unhealthy(reason)` and `set_healthy()` to toggle liveness state.
- `StartupLatch` / `StartupIndicator` — create a pair with `StartupLatch::pair(name)`. Call `mark_started()` to permanently transition the indicator from `Pending` to `Started`.
- `IndicatorStatus` — the return type of `status()` on all three indicator types.

All write handles implement `Clone`; multiple clones drive the same underlying indicator. Dropping all clones of a write handle leaves the paired indicator queryable at its last known state.
