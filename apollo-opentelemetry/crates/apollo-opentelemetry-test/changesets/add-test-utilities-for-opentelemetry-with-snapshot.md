---
type: feat
description: add test utilities for OpenTelemetry with snapshot assertions
---

Provides `TelemetryContext` for capturing spans, metrics, and logs in isolated
test environments. Includes assertion macros (`assert_span!`, `assert_log!`,
`assert_metric!`) and snapshot testing support via insta.

Key features:
- Thread-local telemetry isolation for concurrent test execution
- Automatic provider configuration at startup via `ctor`
- Optional stdout output for debugging (`TelemetryContext::with_stdout()`)
- Serializable telemetry types for YAML snapshot comparisons