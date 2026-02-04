---
type: feat
description: add span! and span_event! macros for telemetry instrumentation
---

Provides concise syntax for creating OpenTelemetry spans and adding events
to the current span. 

The `span!` macro supports optional span kind and
attributes, with the tracer name defaulting to the crate name. 

The `span_event!` macro adds timestamped events with optional attributes to
the currently active span.