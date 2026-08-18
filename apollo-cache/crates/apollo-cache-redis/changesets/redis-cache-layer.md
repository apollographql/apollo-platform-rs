---
type: feat
description: new crate apollo-cache-redis — Redis-backed cache tower layer
---

`apollo-cache-redis` provides a Redis-shaped cache abstraction as a tower layer.

Add it to a service stack with `ServiceBuilderExt::cache_in_redis`, supplying a key
extractor and a value encoder/decoder pair:

```rust
use apollo_cache_redis::{ServiceBuilderExt as _, key_extractors, value_encoders};
use tower::ServiceBuilder;

let svc = ServiceBuilder::new()
    .cache_in_redis(
        "my_cache",
        cache,
        key_extractors::serialize_sha3,
        value_encoders::json_encode,
        value_encoders::json_decode,
    )
    .service(inner);
```

Two built-in key extractors cover the common cases:

- `serialize_sha3` — serde-serialize the request and SHA3-256 the bytes (fixed-length,
  collision-resistant).
- `serialize_plain` — serde-serialize the request and use the bytes directly
  (human-readable).

Both extractors reach every `Serialize` field, so adding a field to the request struct
extends the cache key automatically. **Custom extractors do not have this guarantee** —
if you write one, every new field must be added to the extractor as well, or the cache
will return stale responses.

The `Cache` trait models a key-value backend; implement it for any Redis-shaped store.
Supply a custom encoder/decoder pair for response types that do not use `serde` (e.g.
protobuf or MessagePack) — `value_encoders::json_encode` and `value_encoders::json_decode`
cover `Serialize + DeserializeOwned` types out of the box.

Every lookup emits an `apollo.platform.cache.lookup` span and records to the
`apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=redis`,
`cache.name`, and `cache.status=hit|miss`.
