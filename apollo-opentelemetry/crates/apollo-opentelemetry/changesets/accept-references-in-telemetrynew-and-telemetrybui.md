---
type: refactor
description: accept references in Telemetry::new and Telemetry::builder
---

`Telemetry::new()` and `Telemetry::builder()` now accept any type implementing
`AsRef<OpenTelemetryConfig>`, allowing callers to pass references or wrapper
types without explicit cloning at the call site.