---
type: feat!
description: the rate limiter reads Tokio time, and RateLimitLayer and RateLimitService lose their clock type parameter
---

The rate limiter now measures refill time with `tokio::time::Instant`, as the circuit breaker
already does. A test can pause and advance Tokio time with `tokio::time::pause` and
`tokio::time::advance` to refill a bucket, instead of waiting on the real clock. Pausing time
needs Tokio's `test-util` feature in your dev-dependencies.

**Migration:** `RateLimitLayer<C, K>` is now `RateLimitLayer<K>`, and `RateLimitService<C, K, S>`
is now `RateLimitService<K, S>`. Code that builds a layer with `RateLimitLayer::new` or
`RateLimitLayer::with_key` and lets the types be inferred compiles unchanged; drop the first type
argument wherever you name either type:

```rust
// Before
let layer: RateLimitLayer<governor::clock::DefaultClock, KeyFromExtension> =
    RateLimitLayer::new("server", config);

// After
let layer: RateLimitLayer<KeyFromExtension> = RateLimitLayer::new("server", config);
```
