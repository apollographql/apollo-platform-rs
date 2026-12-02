---
type: feat!
description: try a circuit breaker on live traffic with mode measure, per circuit or per request, and report every circuit's mode
---

A circuit breaker can now measure instead of enforce, so you can see what it would do before it
turns any traffic away:

```yaml
mode: measure   # the default is enforce
```

A measuring circuit opens, recovers and ramps exactly when an enforcing one would, but lets every
request through. `apollo.qos.circuit_breaker.requests` counts a request it would have rejected as
`rejected`, and one its ramp would have held back as `throttled`, with
`apollo.qos.circuit_breaker.mode=measure`. Those requests do not count towards opening or closing
the circuit, just as an enforcing circuit learns nothing from the requests it rejects.
`apollo.qos.circuit_breaker.state` shows the circuit's state, which is the state an enforcing
circuit would be in.

`CircuitBreaker::set_mode` switches the mode of a running circuit. The circuit keeps its state, and
the new mode applies from the next request: switching an open circuit to `enforce` rejects requests
for the rest of its cooldown. Any other setting change needs a new `CircuitBreaker`, whose circuit
starts closed.

To tell whether a reload changed a circuit's settings, compare the old and new
`CircuitBreakerConfig`: it, `RecoveryConfig` and `RampConfig` now implement `PartialEq`. A setting
left out is not equal to the same setting written with the value it falls back to. `mode` is
compared too: if you switch modes with `set_mode`, set the old config's `mode` to the new one
before comparing.

`CircuitBreaker::state` returns the circuit's current state as a `CircuitState`, and
`CircuitState::as_str` gives the value the state metric reports (`closed`, `open` or `half_open`),
for example to log the state of a circuit you replace.

An application can also measure single requests through an enforcing circuit, for example the
requests a caller has marked, without changing the circuit's configuration. A layer built with
`CircuitBreakerLayer::with_call_mode` asks for each request's mode. A request that measures is
forwarded and counted as above, under `mode=measure`, while the circuit keeps enforcing every other
request. Requests that measure do not change when the circuit opens or recovers. Through such a
layer the circuit waits for the protected service to be ready before it rejects a request, rather
than rejecting it at once.

**Dashboards and alerts need updating.** `apollo.qos.circuit_breaker.requests`,
`apollo.qos.circuit_breaker.state`, `apollo.qos.circuit_breaker.transitions` and the
`apollo.qos.circuit_breaker` span now carry `apollo.qos.circuit_breaker.mode`, either `enforce` or
`measure`, so every series these metrics report is new:

- Queries that sum or filter by other attributes keep working. Queries that match the full set of
  attributes need `mode` added.
- Once a circuit measures, its forwarded requests count as `rejected` and `throttled` too. Filter
  alerts and panels on requests actually turned away to `mode=enforce`.
- Filter alerts on `state=open` to `mode=enforce`, so a measuring circuit does not page anyone.
- `apollo.qos.circuit_breaker.requests` and the span carry the mode each request ran in, so a
  circuit that measures some requests reports both `enforce` and `measure`. The state and
  transitions metrics carry the circuit's configured mode.
- When a circuit's mode changes, its state series under the old mode drop to `0` and the
  series under the new mode report the current state, at the next request through each
  layer. No transition is counted.
