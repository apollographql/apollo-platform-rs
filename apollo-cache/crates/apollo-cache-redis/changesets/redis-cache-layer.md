---
type: feat
description: new crate apollo-cache-redis — Redis-backed cache tower layer
---

`apollo-cache-redis` provides a Redis-shaped cache abstraction as a tower layer.

Add it to a service stack with `ServiceBuilderExt::cache_in_redis`, supplying a key
extractor that turns each request into the bytes used as the cache key:

```rust
use apollo_cache_redis::{ServiceBuilderExt as _, key_extractors};
use tower::ServiceBuilder;

let svc = ServiceBuilder::new()
    .cache_in_redis(cache, key_extractors::serialize_sha3)
    .service(inner);
```

Two built-in extractors cover the common cases:

- `serialize_sha3` — serde-serialize the request and SHA3-256 the bytes (fixed-length,
  collision-resistant).
- `serialize_plain` — serde-serialize the request and use the bytes directly
  (human-readable).

Both extractors reach every `Serialize` field, so adding a field to the request struct
extends the cache key automatically. **Custom extractors do not have this guarantee** —
if you write one, every new field must be added to the extractor as well, or the cache
will return stale responses.

The `Cache` trait models a key-value backend; a concrete Redis implementation ships in a
follow-up. Response types must implement `Serialize + DeserializeOwned`.

Every lookup records the `apollo.platform.cache.lookup.duration` histogram and emits an
`apollo.platform.cache.lookup` span, both tagged with `cache.type`, `cache.name`, and
`cache.status` (`hit` or `miss`).
