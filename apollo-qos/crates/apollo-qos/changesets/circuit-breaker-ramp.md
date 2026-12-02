---
type: feat
description: ramp a circuit breaker's traffic back up gradually after it recovers
---

A recovering circuit can now let traffic back in a step at a time rather than all at once. Set
`recovery.ramp` to a list of shares and how long each one lasts:

```yaml
recovery:
  ramp:
    steps: [0.05, 0.15, 0.25, 0.40, 0.55, 0.70, 0.85, 1.0]
    step_duration: 30s   # 5% for 30 s, then 15%, ... every request after 210 s
```

The ramp starts with the first request after `open_duration`, which it always admits, and keeps
going after the circuit closes, until it reaches the last step. Trial requests come only from the
share it admits. If the circuit opens again, the ramp is discarded and the next recovery starts it
from the first step. The share is exact: at `0.05`, the circuit admits one request in every 20.

A request the ramp turns away gets a `503 Service Unavailable` with `Retry-After: 1`, carrying the
new `CircuitThrottled` error, with diagnostic code `qos::circuit_throttled`. The ramp can still be
turning requests away after the circuit has closed, so `is_circuit_open` returns `false` for these
requests; use the new `is_circuit_throttled` to detect them. `apollo.qos.circuit_breaker.requests`
counts them with status `throttled`. Dashboards and alerts that sum `rejected` to show all shed
requests need to add `throttled`.

Each step must be greater than `0.0` and at most `1.0`, greater than the one before, and the last
must be `1.0`. `step_duration` must be greater than zero.
