---
type: feat!
description: replace `crate_name!` macro with `default_instrumentation_scope!`
---

The `crate_name!` macro has been replaced with `default_instrumentation_scope!`,
which returns a `&'static InstrumentationScope` containing both the crate name
and version. This provides richer telemetry metadata and aligns with OpenTelemetry
best practices for instrumentation scoping.

The `span!` macro, `#[traced]` attribute, `TracedLayer`, and `TracedService` now
accept an `&InstrumentationScope` instead of a tracer name string.

Migration:
```rust
// Before
use apollo_opentelemetry::crate_name;
let tracer = opentelemetry::global::tracer(crate_name!());
.traced(crate_name!(), |req| SpanBuilder::from_name("handle"))
#[traced("my-tracer", "span-name")]

// After
use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::trace::TracerProvider;
let tracer = opentelemetry::global::tracer_provider()
    .tracer_with_scope(default_instrumentation_scope!().clone());
.traced(default_instrumentation_scope!(), |req| SpanBuilder::from_name("handle"))
#[traced(default_instrumentation_scope!(), "span-name")]
```