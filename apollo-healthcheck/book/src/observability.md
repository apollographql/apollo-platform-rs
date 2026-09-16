# Observability Reference

## Metrics

All metrics use the `apollo.health` namespace and are emitted via OpenTelemetry.

### apollo.health.indicator.transitions

Counter incremented on every state transition for a named indicator.

| Attribute | Values |
|-----------|--------|
| `apollo.health.indicator.name` | The name of the indicator, unique within the instrumented application |
| `apollo.health.indicator.type` | `liveness`, `readiness`, or `startup` |
| `apollo.health.indicator.state.from` | `healthy`, `unhealthy`, or `pending` |
| `apollo.health.indicator.state.to` | `healthy`, `unhealthy`, or `started` |

### apollo.health.indicator.states

UpDownCounter. Holds `1` while an indicator is in the named state, `0` otherwise.
Use this gauge to alert on prolonged unhealthy or pending states.

| Attribute | Values |
|-----------|--------|
| `apollo.health.indicator.name` | The name of the indicator, unique within the instrumented application |
| `apollo.health.indicator.type` | `liveness`, `readiness`, or `startup` |
| `apollo.health.indicator.state` | `unhealthy` or `pending` |

### apollo.health.probe.requests

Counter incremented on every request handled by the probe service.

| Attribute | Values |
|-----------|--------|
| `apollo.health.probe.type` | `liveness`, `readiness`, or `startup` |
| `http.response.status_code` | `200` or `503` |

## Structured logs

When an indicator's state changes, these log events are emitted:

| Event | Level | Trigger |
|-------|-------|---------|
| `indicator unhealthy` | `WARN` | Any indicator transitions to unhealthy |
| `indicator recovered` | `INFO` | Any indicator transitions back to healthy |
| `startup latch fired` | `INFO` | A startup latch transitions to started |

Each event carries `apollo.health.indicator.name` and `apollo.health.indicator.type`
fields. `indicator unhealthy` events also include `apollo.health.indicator.reason`
with the string passed to the signal call.

`indicator recovered` events also include `apollo.health.indicator.recovery_method`:
- `ttl` if the indicator automatically recovered because the readiness TTL elapsed
- `explicit` if the application marked the indicator recovered

`startup latch fired` events always carry `apollo.health.indicator.recovery_method: explicit`.

## Response body format

Every probe endpoint returns a JSON body. The top-level `status` is `"healthy"` when
all indicators pass and `"unhealthy"` otherwise.

**All healthy — HTTP 200:**
```json
{
  "status": "healthy",
  "indicators": {
    "backpressure": { "status": "healthy" },
    "process":      { "status": "healthy" }
  }
}
```

**Any unhealthy — HTTP 503.** `reason` is the string from the most recent unhealthy
signal; `since` is an RFC 3339 timestamp:
```json
{
  "status": "unhealthy",
  "indicators": {
    "backpressure": {
      "status": "unhealthy",
      "reason": "queue depth exceeded",
      "since": "2026-04-22T14:01:00Z"
    },
    "process": { "status": "healthy" }
  }
}
```

**Startup latch before `mark_started` — HTTP 503:**
```json
{
  "status": "unhealthy",
  "indicators": {
    "init": { "status": "pending" }
  }
}
```

**Startup latch after `mark_started` — HTTP 200:**
```json
{
  "status": "healthy",
  "indicators": {
    "init": { "status": "healthy" }
  }
}
```
