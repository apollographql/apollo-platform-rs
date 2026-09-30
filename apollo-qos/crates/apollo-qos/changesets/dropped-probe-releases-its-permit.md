---
type: fix!
description: a dropped circuit-breaker probe hands the probe to the next request
---

Dropping the half-open probe before the inner service responds, for example because the
client disconnected, no longer reopens the circuit. Previously every caller then waited
another full `open_duration`. Now the circuit stays half-open, records no transition, and
the next request becomes the probe without another wait. Probes stay one at a time, and
anything the dropped call reports later is ignored.

A probe still in flight `open_duration` after dispatch counts as failed and reopens the
circuit, as before. Each replacement probe gets its own `open_duration` deadline.

**Migration:** a dependency whose callers keep dropping the probe now receives probes
back to back, still one at a time, instead of one per `open_duration`. If you relied on
the extra cooldown, put a `TimeoutLayer` inside the breaker so a slow probe completes as
an error, which reopens the circuit.
