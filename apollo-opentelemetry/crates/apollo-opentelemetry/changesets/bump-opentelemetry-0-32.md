---
type: chore
description: bump opentelemetry dependencies to 0.32 and trim default features
---

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`,
`opentelemetry-http`, `opentelemetry-semantic-conventions`, `opentelemetry-aws`,
`opentelemetry-datadog`, and `tracing-opentelemetry` to their latest releases, and
disables default features on the crates that don't need them. `opentelemetry-otlp`
now enables `tls-aws-lc` explicitly so the OTLP exporter's TLS backend matches the
`aws-lc-rs` crypto provider already used elsewhere in the workspace.