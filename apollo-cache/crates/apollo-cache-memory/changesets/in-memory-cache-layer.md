---
type: feat
description: new crate apollo-cache-memory — in-memory TinyLFU cache tower layer
---

`apollo-cache-memory` provides an in-memory cache as a tower layer.

Add it to a service stack with `ServiceBuilderExt::cache_in_memory`:

```rust
use apollo_cache_memory::{InMemoryConfig, ServiceBuilderExt as _};
use tower::ServiceBuilder;

let svc = ServiceBuilder::new()
    .cache_in_memory::<MyResponse>(InMemoryConfig {
        name: "my_cache".to_string(),
        limit: 512,
    })
    .service(inner);
```

The request type must implement `Hash`. The cache key is derived by hashing the full request value, so every input the inner service reads must be part of the request type.

Stack multiple `cache_in_memory` layers to build a multi-tier cache; the outermost layer is checked first.
