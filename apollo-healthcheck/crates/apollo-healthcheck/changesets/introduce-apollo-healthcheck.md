---
type: feat
description: introduce apollo-healthcheck
---

A new platform library crate housing the health indicator primitives that back the
Apollo probe service.

This change ships the three internal state machines:

- `ReadinessIndicator` — reports whether a component can accept traffic. Recovers
  automatically after a configurable TTL or on explicit clear; repeated unhealthy
  signals reset the TTL window. Uses `quanta::Clock` for time so tests can drive TTL
  transitions deterministically with `Clock::mock()`. There is no background timer task
  — the deadline is checked at query time — so the crate carries no tokio runtime
  dependency.
- `LivenessIndicator` — reports catastrophic component failure. Transitions are manual
  only; there is no TTL.
- `StartupLatch` — transitions from pending to started exactly once. The transition is
  irreversible; calling `mark_started` again after the latch has fired is a no-op.

All symbols are `pub(crate)` for now — the observable API surface (signal-pair write
handles, the probe service, and the JSON response format) lands in follow-up changes.
