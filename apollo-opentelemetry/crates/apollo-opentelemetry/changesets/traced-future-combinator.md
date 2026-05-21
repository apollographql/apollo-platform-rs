---
type: feat
description: expose TracedFuture::new constructor and TracedFutureExt::traced combinator
---

`TracedFuture` now has a public constructor, and any future can be wrapped
directly via the new `TracedFutureExt::traced` extension trait. Both forms
create the span lazily on first poll, so a future that is dropped before
being polled emits no span.

```rust
use apollo_opentelemetry::tower::TracedFutureExt;
use opentelemetry::trace::SpanBuilder;

let result = some_future
    .traced(scope, SpanBuilder::from_name("work"))
    .await;
```

This is the recommended way for tower layers to wrap their own response
futures with a span without forcing callers to compose a separate
`TracedLayer` through `ServiceBuilder`.
