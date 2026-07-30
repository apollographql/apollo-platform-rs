---
type: feat
description: new crate apollo-cache-memory — in-memory TinyLFU cache tower layer
---

`apollo-cache-memory` provides an in-memory TinyLFU cache as a tower layer.

Add it to a service stack with `ServiceBuilderExt::cache_in_memory`. Set the default
entry limit for your service by supplying it as a type parameter on `InMemoryConfig<N>` —
users can override it with `limit:` in YAML.

```rust
use apollo_cache_memory::{InMemoryConfig, InMemoryCacheService, ServiceBuilderExt as _};
use tower::ServiceBuilder;

// 256 entries by default; users can raise or lower it with `limit:` in YAML.
type MyCacheConfig = InMemoryConfig<256>;

let svc: InMemoryCacheService<_, MyRequest, MyResponse> = ServiceBuilder::new()
    .cache_in_memory(MyCacheConfig {
        name: "my_cache".to_string(),
        limit: None,
    })
    .service(inner);
```

The request type must implement `Hash + Eq`. The full request value is used as the cache
key, so every input the inner service reads must be part of the request type.

Stack multiple `cache_in_memory` layers to build a multi-tier cache; the outermost layer
is checked first.

Every lookup emits an `apollo.platform.cache.lookup` span and records to the
`apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=memory`,
`cache.name`, and `cache.status=hit|miss`. The current entry count is reported via the
`apollo.platform.cache.memory.size` gauge (polled every 30 seconds).
