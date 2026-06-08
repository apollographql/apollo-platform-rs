# apollo-healthcheck

Standard liveness, readiness, and startup probe endpoints for tower-based services.

`apollo-healthcheck` gives services a consistent way to expose health probe endpoints.
Application layers signal health state changes through write handles. The crate
aggregates those signals and responds to probe requests accordingly.

## Developer Guide

- **[Probe Model](./probe-model.md)** — Signal pairs, the three probe types, and when to use each
- **[Integration Guide](./integration.md)** — Building the service, wiring `HealthReporterLayer`, and configuration

## User Guide

- **[Configuration Reference](./configuration.md)** — All configuration fields, defaults, and their effects
- **[Observability Reference](./observability.md)** — Metrics, structured logs, and response body format
