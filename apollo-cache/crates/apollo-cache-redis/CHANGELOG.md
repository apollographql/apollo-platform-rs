# Changelog

All notable changes to **apollo-cache-redis** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0]

### ✨ Features

#### add RedisCache backend with namespacing and configurable TTL ([#524](https://github.com/apollographql/apollo-platform-rs/pull/524)) by @DMallare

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

#### new crate apollo-cache-redis — Redis-backed cache tower layer ([#520](https://github.com/apollographql/apollo-platform-rs/pull/520)) by @DMallare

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


