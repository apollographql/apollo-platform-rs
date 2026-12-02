---
type: feat
description: compare circuit breaker settings across a reload, and read a circuit's state
---

To tell whether a reload changed a circuit's settings, compare the old and new
`CircuitBreakerConfig`: it, `RecoveryConfig` and `RampConfig` now implement `PartialEq`.
`recovery.failure_rate_threshold` left out is not equal to the same value written out, even though
it falls back to the circuit's `failure_rate_threshold`. `mode` is compared too: if you switch
modes with `set_mode`, set the old config's `mode` to the new one before comparing.

`CircuitBreaker::state` returns the circuit's current state as a `CircuitState`, and
`CircuitState::as_str` gives the value the state metric reports (`closed`, `open` or `half_open`),
for example to log the state of a circuit you replace.
