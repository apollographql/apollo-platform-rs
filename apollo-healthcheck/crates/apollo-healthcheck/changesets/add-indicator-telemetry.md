---
type: feat
description: emit OTel metrics and structured logs for indicator state transitions and probe requests
---

Adds observability signals for health indicator state transitions and probe requests.

Counters added: 
- `apollo.health.indicator.transitions` — incremented on every state change, with `apollo.health.indicator.name`, `apollo.health.indicator.type`, `apollo.health.indicator.state.from`, and `apollo.health.indicator.state.to` attributes
- `apollo.health.probe.requests` — incremented per probe request with attributes `apollo.health.probe.type` and `http.response.status_code`

Gauge added:
- `apollo.health.indicator.states` — `1` while an indicator is in the named state, `0` otherwise; the `apollo.health.indicator.state` attribute carries the state name (`unhealthy`, `pending`)


Logs added:
- A `WARN` log is emitted on unhealthy transitions.
- An `INFO` log is emitted on recovery.
