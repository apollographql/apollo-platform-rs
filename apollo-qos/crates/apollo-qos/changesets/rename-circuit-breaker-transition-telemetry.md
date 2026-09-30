---
type: feat!
description: rename the circuit-breaker transition counter, attributes and span event
---

The circuit breaker's transition telemetry is now named after the transition, so
`apollo.qos.circuit_breaker.state` names only the state attribute and metric:

| Signal | Before | After |
|---|---|---|
| Counter | `apollo.qos.circuit_breaker.state.transitions` | `apollo.qos.circuit_breaker.transitions` |
| Attributes | `apollo.qos.circuit_breaker.state.from`, `apollo.qos.circuit_breaker.state.to` | `apollo.qos.circuit_breaker.transition.from`, `apollo.qos.circuit_breaker.transition.to` |
| Span event | `apollo.qos.circuit_breaker.state.changed` | `apollo.qos.circuit_breaker.transition` |

The `apollo.qos.circuit_breaker.requests` counter, the `apollo.qos.circuit_breaker.state`
metric and the `apollo.qos.circuit_breaker` span keep their names.

**Migration:** update dashboards, alerts and trace queries that use the old names.
