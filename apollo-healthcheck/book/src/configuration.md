# Configuration Reference

All configuration lives under a single `HealthEndpointsConfig` block. Every field has a
default, so you only need to supply the values you want to change.

```yaml
recovery_ttl: 45s
paths:
  liveness:  /health/live
  readiness: /health/ready
  startup:   /health/startup
```

## recovery_ttl

**Default:** `30s`

How long a readiness indicator stays unhealthy before automatically recovering. Accepts
human-readable durations: `30s`, `5m`, `1h30m`. Each new unhealthy signal resets the
window. A shorter TTL resumes traffic faster after a transient fault; a longer TTL gives
the underlying condition more time to clear before traffic is restored.

## paths.liveness

**Default:** `/health/live`

URL path for the liveness probe. Returns `200 OK` when all liveness indicators are
healthy, `503 Service Unavailable` otherwise.

## paths.readiness

**Default:** `/health/ready`

URL path for the readiness probe. Returns `200 OK` when all readiness indicators are
healthy, `503 Service Unavailable` otherwise.

## paths.startup

**Default:** `/health/startup`

URL path for the startup probe. Returns `503 Service Unavailable` while any startup
indicator is pending, `200 OK` once all have fired.