---
type: feat!
description: add explicit tracer name parameter to traced layer and service

---

`TracedLayer::new()`, `TracedService::new()`, and `ServiceBuilderExt::traced()`
now require a tracer name parameter. This allows callers to control which
tracer is used for span creation rather than using a hardcoded tracer name.

A new `crate_name!` macro is provided to conveniently obtain the calling
crate's name for use as a tracer or meter name.

Migration: Add a tracer name parameter to all `traced()` calls:
```rust
// Before
.traced(|req| SpanBuilder::from_name("handle"))

// After
.traced(crate_name!(), |req| SpanBuilder::from_name("handle"))
```
