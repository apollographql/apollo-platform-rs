---
type: feat
description: stop counting circuit breaker outcomes older than max_sample_age
---

A circuit breaker can now ignore old evidence. Set `max_sample_age` and an outcome stops counting
towards opening the circuit once it is that old. This matters for a dependency called only a few
times an hour, which until now was judged on failures from long ago:

```yaml
window_size: 100
min_requests: 10
consecutive_failures: 5
max_sample_age: 60s
```

- Each time the circuit records an outcome, it first drops the outcomes at least `max_sample_age`
  old. An idle circuit keeps its old outcomes until the next one arrives, which is then judged
  without them.
- `min_requests` counts only the outcomes still in date. A dependency with fewer than
  `min_requests` calls per `max_sample_age` never has enough outcomes for the failure rate, and
  opens only on `consecutive_failures`. Choose `min_requests` at or below the calls you expect
  within `max_sample_age`.
- The `consecutive_failures` count starts again once its most recent failure is `max_sample_age`
  old. With the settings above, a dependency that fails every 30 seconds still opens the circuit
  at its fifth failure, while four failures in the morning and one in the afternoon do not.
- Trial requests while the circuit recovers are not affected.

`max_sample_age` accepts durations above `0` and up to `24h`. When it is absent, outcomes leave
only as newer ones push them out, as before. Setting it adds about 4 bytes of memory per
`window_size` slot, 4 MB at the largest window.
