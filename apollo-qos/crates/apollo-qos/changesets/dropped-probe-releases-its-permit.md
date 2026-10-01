---
type: fix!
description: a dropped circuit-breaker probe hands the probe to the next request
---

When the half-open probe is dropped before the inner service responds, the circuit stays
half-open and the next request becomes the probe without another wait. Anything the
dropped call reports later is ignored. A probe still in flight `open_duration` after
dispatch counts as failed and reopens the circuit.
