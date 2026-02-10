---
type: feat
description: add #[traced] attribute macro for function instrumentation
---

Provides a declarative way to instrument functions with OpenTelemetry spans.
The macro supports both sync and async functions, custom span names, span kinds,
and attributes. Function parameters can be annotated with `#[attr]` to automatically
capture them as span attributes.