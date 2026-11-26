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

With `max_sample_age` set:

- `min_requests` counts only recent outcomes. If a dependency gets fewer than `min_requests` calls
  within `max_sample_age`, only `consecutive_failures` can open its circuit, so set `min_requests`
  no higher than the calls you expect in that time.
- A run of consecutive failures starts again once its latest failure is `max_sample_age` old. With
  the settings above, a failure every 30 seconds still opens the circuit at the fifth, while four
  failures in the morning and one in the afternoon don't.
- Requests let through to test recovery are not affected.

`max_sample_age` accepts durations above `0` and up to `24h`. Leaving it out keeps today's
behaviour. Setting it uses about 4 MB more memory at the largest `window_size`.
