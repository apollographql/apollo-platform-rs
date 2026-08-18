---
type: feat
description: add RedisCache backend with namespacing and configurable TTL
---

`apollo-cache-redis` now ships a concrete Redis backend: `RedisCache`, built from
`RedisCacheConfig`.

Parse the config from YAML with `apollo-configuration` and call `build()` to get a cache
ready to pass to `ServiceBuilderExt::cache_in_redis`:

```rust
use apollo_cache_redis::{RedisCacheConfig, ServiceBuilderExt as _, key_extractors, value_encoders};
use apollo_configuration::parse_yaml;
use tower::ServiceBuilder;

let config = parse_yaml::<RedisCacheConfig>(yaml, &Default::default())?;
let cache = config.build().await?;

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

**Key namespacing** — every cache key is prefixed with `[$namespace:]$name:[$key_prefix:]`,
keeping entries isolated from other caches that share the same Redis instance. Set
`namespace` and `key_prefix` in the YAML config.

**TTL reset on read** — by default (`reset_ttl_on_get: true`), a cache hit refreshes the
entry's TTL so frequently-accessed entries stay alive. Set `reset_ttl_on_get: false` to
disable this.

**Startup connectivity check** — set `required_to_start: true` to have `build()` verify
that Redis is reachable before returning. Without it, connectivity errors surface on the
first cache operation.
