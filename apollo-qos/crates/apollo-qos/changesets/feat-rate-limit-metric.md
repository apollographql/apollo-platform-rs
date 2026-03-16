---
type: feat!
description: add metric counting rate limiting results
---

Introduce the `apollo.platform.qos.limits.requests` metric, a counter with attributes:
- `limit.kind` - `concurrency` or `rate`
- `limit.name` - name of the limit
- `limit.status` - `accepted` or `rejected` based on if the request was rate limited

When creating a `RateLimitLayer` or `ConcurrencyLimitLayer`, you must now provide a scope name:
```rust
let service = ServiceBuilder::new()
    .layer(ConcurrencyLimitLayer::new("server", config.concurrency))
    .layer(RateLimitLayer::new("server", config.rate_limit))
    .service(service);
```

This lets you distinguish between server, client, or any internal limits you might have.

The recommended scope name for your main limits on incoming requests is "server".
