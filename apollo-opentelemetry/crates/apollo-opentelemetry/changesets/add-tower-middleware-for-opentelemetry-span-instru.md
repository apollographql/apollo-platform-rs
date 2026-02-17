---
type: feat
description: add tower middleware for OpenTelemetry span instrumentation
---

Adds a new `tower` feature that provides `Layer` and `Service` implementations
for instrumenting tower services with OpenTelemetry spans.

- `ServiceBuilderExt::traced()` - wraps services with span instrumentation. Takes
  a closure that returns a `SpanBuilder`, and creates the span lazily on first
  poll (ensuring spans are only started when work actually begins).
- `ServiceBuilderExt::record_result()` - sets span status based on the service's
  `Result`: `Ok` sets status to Ok, `Err` sets status to Error with the message.