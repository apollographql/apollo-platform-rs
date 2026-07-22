---
type: feat
description: new apollo-cache crate with Cache/CacheConfig traits and tower layer
---

`apollo-cache` is a new crate that provides tower-based multi-tier caching. Add it to a
service stack with `ServiceBuilderExt::cache`:

```rust
use apollo_cache::ServiceBuilderExt as _;
use tower::ServiceBuilder;

let svc = ServiceBuilder::new()
    .cache(l1_cache)
    .cache(l2_cache)
    .service(inner);
```

The `Cache` trait defines the get/set contract that backends implement; `CacheConfig`
provides an async `build()` for constructing backends from configuration. Both are
designed for third-party implementation — no change to `apollo-cache` is needed to add a
custom backend.

Request types must implement `Hash + Eq + Clone`. The cache key is derived from the full
request value, ensuring the inner service can only observe data that is part of the key.
