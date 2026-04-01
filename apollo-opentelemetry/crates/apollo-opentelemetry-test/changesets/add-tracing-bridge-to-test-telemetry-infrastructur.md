---
type: feat
description: add `tracing` bridge to test telemetry infrastructure
---

The test harness now installs an `opentelemetry-appender-tracing` bridge alongside the existing `log` bridge. Both route through `TestScopedLoggerProvider`, so logs emitted via `tracing::` macros are captured by whichever `TelemetryContext` is active on the current thread.
