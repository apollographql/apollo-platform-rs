---
type: feat!
description: tag body size limit rejections with metrics and a span attribute
---

`BodySizeLimitLayer` and `BodySizeLimitService` now record observability
signals on every request:

- The shared `apollo.platform.qos.limits.requests` counter is incremented
  with `limit.kind = "body_size"`, `limit.name = <name>`, and
  `limit.status = "accepted"` or `"rejected"`. This is the same counter used
  by the rate limit and concurrency limit layers.
- On rejection, the active tracing span is annotated with
  `apollo.qos.body_size_limit.exceeded = true`, so an operator can correlate
  individual rejections with distributed traces when one is sampled.

**Migration:** `BodySizeLimitLayer::new` now takes a `name` argument used to
tag the metric. The recommended name for limiting incoming network requests
is `"server"`, matching the other QoS layers. Distinct names let operators
distinguish between multiple body-size-limited services in the same process.

```rust
// Before
let layer = BodySizeLimitLayer::new(1024 * 1024);

// After
let layer = BodySizeLimitLayer::new("server", 1024 * 1024);
```
