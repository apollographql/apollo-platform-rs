---
type: feat
description: add telemetry instrumentation macros and IntoValue trait
---

Adds macros for OpenTelemetry instrumentation:

- `span!` - creates spans with optional kind and attributes
- `span_event!` - adds events to the current span
- `#[traced]` - attribute macro for automatic function instrumentation

The `IntoValue` trait enables custom types to be used as span attributes.
Use `impl_into_value!` to implement it for your types.
