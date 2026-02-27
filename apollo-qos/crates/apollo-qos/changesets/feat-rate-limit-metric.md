---
type: feat!
description: add metric counting rate limiting results
---

Introduce the `apollo.platform.qos.rate_limit.requests` metric, a counter with attributes:
- `rate_limit.scope` - name of the rate limit
- `rate_limit.status` - `accepted` or `rejected` based on if the request was rate limited

When creating a `RateLimitLayer`, you must now provide a scope name:
```rust
let service = ServiceBuilder::new()
    .layer(RateLimitLayer::new("server", config))
    .service(service);
```

This lets you distinguish between server, client, or any internal rate limits you might have.

The recommended scope name for your main rate limit on incoming requests is "server".
