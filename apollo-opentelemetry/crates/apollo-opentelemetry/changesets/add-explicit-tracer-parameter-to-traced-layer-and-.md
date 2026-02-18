---
type: feat!
description: add explicit instrumentation scope to traced layer, service, and macros

---

`TracedLayer::new()`, `TracedService::new()`, and `ServiceBuilderExt::traced()`
now require a `&'static InstrumentationScope` parameter. The `span!` macro and
`#[traced]` attribute now accept an optional `InstrumentationScope` expression
as the first argument to control which tracer is used for span creation.

The `default_instrumentation_scope!` macro returns a cached `&'static InstrumentationScope`
for the calling crate (using `LazyLock`), making it efficient to use in hot paths.

### Tower middleware migration

Add an instrumentation scope parameter to all `traced()` calls:
```rust
// Before
.traced(|req| SpanBuilder::from_name("handle"))

// After
.traced(default_instrumentation_scope!(), |req| SpanBuilder::from_name("handle"))
```

### Macro migration

The `span!` and `#[traced]` macros now accept an `&InstrumentationScope` expression
instead of a string literal for explicit scope:
```rust
// Before (string literal tracer name - no longer supported)
span!("my-tracer", "span-name")
#[traced("my-tracer", "span-name")]

// After (InstrumentationScope expression)
span!(my_scope, "span-name")
#[traced(my_scope, "span-name")]

// Or use the default scope macro
span!(default_instrumentation_scope!(), "span-name")
#[traced(default_instrumentation_scope!(), "span-name")]
```
