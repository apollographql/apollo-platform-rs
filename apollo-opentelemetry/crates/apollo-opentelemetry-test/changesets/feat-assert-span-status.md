---
type: feat
description: assert status in `assert_span!`
---

Adds span status checking to the `assert_span!` macro. The `status =` argument takes a pattern that the status must match,
similar to the Rust built-in `matches!()` macro. This lets you match on status alone or optionally check error descriptions.

```rust
assert_span!(ctx, "db.client.operation.duration", status = Status::Ok);
assert_span!(ctx, "db.client.operation.duration", kind = SpanKind::Client, status = Status::Error { .. });
assert_span!(ctx,
    "db.client.operation.duration",
    status = Status::Error { description } if description.contains("timeout"),
    "db.operation.name" = "HGET",
);
```
