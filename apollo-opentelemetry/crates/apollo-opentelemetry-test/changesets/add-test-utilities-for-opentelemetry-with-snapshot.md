---
type: feat
description: add test utilities for OpenTelemetry with snapshot assertions
---

Provides `TelemetryContext` for capturing spans, metrics, and logs in isolated
test environments. Includes assertion macros (`assert_span!`, `assert_log!`,
`assert_metric!`) and snapshot testing support via insta.
