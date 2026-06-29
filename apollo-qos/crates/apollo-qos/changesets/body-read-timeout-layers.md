---
type: feat!
description: add request and response body read timeout layers
---

Adds `RequestBodyReadTimeoutLayer` and `ResponseBodyReadTimeoutLayer` for enforcing read deadlines on HTTP body streams.

Two timeout modes are independently configurable:

- `per_chunk` — resets on each successful chunk received; detects a stream that stalls without fully disconnecting
- `total` — a single deadline for the entire body

When a request body deadline fires, the layer responds immediately with `408 Request Timeout` without involving the inner service. When a response body deadline fires, the error propagates from the body's `poll_frame` to the caller reading it.

Configure via `QosConfig`:

```yaml
request_read_timeout:
  per_chunk: 5s
  total: 60s

response_read_timeout:
  per_chunk: 5s
  total: 30s
```

Or construct layers directly with `Duration` values:

```rust
use apollo_qos::body_read_timeout::{RequestBodyReadTimeoutLayer, ResponseBodyReadTimeoutLayer};
use std::time::Duration;

let request_layer = RequestBodyReadTimeoutLayer::new(
    Some(Duration::from_secs(5)),  // per-chunk deadline
    Some(Duration::from_secs(60)), // total deadline
);

let response_layer = ResponseBodyReadTimeoutLayer::new(
    Some(Duration::from_secs(5)),
    Some(Duration::from_secs(30)),
);
```

**Breaking change:** Two new fields are added to `QosConfig`. Callers that construct `QosConfig` with struct literal syntax must add both fields:

```rust
QosConfig {
    // existing fields ...
    request_read_timeout: None,
    response_read_timeout: None,
}
```

Callers that parse `QosConfig` from YAML are unaffected.
