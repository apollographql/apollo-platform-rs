---
type: feat!
description: add tower layer that rejects oversized request bodies with 413
---

`BodySizeLimitLayer` and `BodySizeLimitService` cap the byte size of incoming
request bodies and reject anything over the limit with `413 Payload Too Large`.

The layer wraps the request body in a byte-counting wrapper and short-circuits
the response future the moment the configured threshold is crossed, without
requiring the inner service or any downstream reader to observe and propagate
a body-size error. The inner service's result is discarded once the threshold
is crossed.

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::body_size::BodySizeLimitLayer;
use tower::ServiceBuilder;

let _service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    // Reject any request whose body exceeds 1 MiB.
    .layer(BodySizeLimitLayer::new(1024 * 1024))
    .service(inner);
```

The layer must be placed after `apollo_errors::tower_http::ErrorLayer` so the
rejection is formatted into a response, and after any CORS layer if you have
web browser clients.
