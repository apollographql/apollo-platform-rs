---
type: feat
description: add telemetry initialization from configuration
---

Adds the ability to initialize OpenTelemetry providers (traces, metrics, logs) from configuration. The new `Telemetry` struct provides unified management with automatic shutdown.

Supported exporters (via feature flags):
- `otlp` - OTLP HTTP and gRPC exporters
- `honeycomb` - Honeycomb with team authentication
- `new-relic` - New Relic with license key authentication
- `grafana-cloud` - Grafana Cloud with Basic auth
- `datadog-otlp` - Datadog OTLP intake endpoints