---
type: feat
description: judge a circuit breaker's recovery on several trial requests, with its own threshold
---

A recovering circuit can now test the dependency with more than one request. After
`open_duration`, it lets up to `recovery.trials` trial requests through at once and judges
them against a failure-rate threshold. It reopens as soon as enough trials fail to reach the
threshold, and closes as soon as enough succeed that the rest no longer can, without waiting for
every trial to finish:

```yaml
failure_rate_threshold: 0.5
recovery:
  trials: 10   # 5 failed trials reopen the circuit; 6 successful ones close it
```

Recovery uses `failure_rate_threshold` unless you set `recovery.failure_rate_threshold`, which
applies to trial requests only. Set it lower to ask more of a recovering dependency than of a
healthy one:

```yaml
failure_rate_threshold: 0.5     # a healthy circuit opens at 50% failures
recovery:
  trials: 10
  failure_rate_threshold: 0.2   # 2 failed trials reopen it; 9 successful ones close it
```

Each trial takes a slot and keeps it after it reports, so one recovery admits at most
`recovery.trials` requests. A request that arrives while every trial slot is in use is rejected
with `Retry-After: 1`. A trial still in flight `open_duration` after it was sent counts as a
failure. A trial the caller drops, or whose response the classifier ignores, frees its slot for
another request without counting.

`recovery.trials` defaults to `1` and accepts values up to `1000000`. With the default, a single
request decides recovery, as before, and `recovery.failure_rate_threshold` has no effect.

`recovery.failure_rate_threshold` must be above `0` and at most `failure_rate_threshold`. A
higher value would let the circuit close at failure rates that trip it again, so it would keep
opening and closing; such a configuration is rejected with an error that names both values.
Equal values are accepted.
