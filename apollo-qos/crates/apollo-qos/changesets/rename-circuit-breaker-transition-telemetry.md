---
type: feat!
description: rename the circuit-breaker transition counter, attributes and span event
---

Transitions are reported as the `apollo.qos.circuit_breaker.transitions` counter and the
`apollo.qos.circuit_breaker.transition` span event, with `apollo.qos.circuit_breaker.transition.from`
and `apollo.qos.circuit_breaker.transition.to` attributes.
