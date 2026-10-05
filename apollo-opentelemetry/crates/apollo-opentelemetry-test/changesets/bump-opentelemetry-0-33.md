---
type: chore!
description: update opentelemetry dependencies to 0.33
---

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-appender-log` and
`opentelemetry-appender-tracing` to 0.33. `TelemetryContext` returns
OpenTelemetry SDK span, log and metric data, so tests must use `opentelemetry`
0.33 as well.
