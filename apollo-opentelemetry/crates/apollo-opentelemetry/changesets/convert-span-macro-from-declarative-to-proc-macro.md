---
type: feat
description: add explicit parent context support to span! macro

---

The `span!` macro now supports an optional `parent:` parameter to specify
an explicit parent context instead of using the current context.

This is useful when you need to create spans with a specific parent, such as
when passing context across task boundaries or when the parent context was
captured earlier:

```rust
use apollo_opentelemetry::span;
use opentelemetry::Context;
use opentelemetry::trace::TraceContextExt;

let parent_span = span!("parent");
let parent_cx = Context::current_with_span(parent_span);

// Create a child span with explicit parent
span!("child", parent: &parent_cx, || {
    // This span's parent comes from parent_cx, not Context::current()
});

// Works with all forms: return, closure, async
let _span = span!("name", parent: &parent_cx);
span!("async-child", parent: &parent_cx, async { /* ... */ }).await;
```
