---
type: feat
description: add `FutureExt::with_guard` for tying guard lifetime to a future
---

`FutureExt::with_guard` attaches a guard to a future so it is dropped when the future resolves
or is cancelled. Import `FutureExt` from `apollo_opentelemetry::metrics` and call `with_guard`
on any future:

```rust
use apollo_opentelemetry::metrics::{FutureExt, UpDownCounterExt};

async fn handle(active: UpDownCounter<i64>, req: Request) -> Response {
    // Guard is dropped when process() resolves, or immediately if this future is cancelled.
    process(req).with_guard(active.track([])).await
}
```
