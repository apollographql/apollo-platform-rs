---
type: feat
description: add tower middleware for OpenTelemetry span instrumentation
---

Adds a new `tower` feature that provides `Layer` and `Service` implementations
for instrumenting tower services with OpenTelemetry spans. Use the
`ServiceBuilderExt::with_span` method to wrap services with automatic span
creation.