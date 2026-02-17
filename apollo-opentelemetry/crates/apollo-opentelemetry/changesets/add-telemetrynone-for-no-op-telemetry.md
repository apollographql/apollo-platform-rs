---
type: feat
description: add `Telemetry::none()` for no-op telemetry
---

Creates a telemetry instance with no providers or output, useful for tests
or when telemetry should be completely disabled without configuration parsing.