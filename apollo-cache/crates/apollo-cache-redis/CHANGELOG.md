# Changelog

All notable changes to **apollo-cache-redis** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.2]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.1.0]

### ✨ Features

#### cache Tower service responses in Redis ([#520](https://github.com/apollographql/apollo-platform-rs/pull/520), [#524](https://github.com/apollographql/apollo-platform-rs/pull/524)) by @DMallare

`apollo-cache-redis` adds Redis-backed response caching to Tower services. Parse
`RedisCacheConfig` from YAML and call `build()` to create the cache:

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

Two built-in key extractors cover the common cases:

- `serialize_sha3` hashes the request’s JSON serialization with SHA3-256.
- `serialize_plain` uses the JSON bytes directly as a human-readable key.

Ensure serialization or your custom key extractor includes every input that affects
the cached response. Fields skipped during serialization do not contribute to the key.

Use `value_encoders::json_encode` and `value_encoders::json_decode` for response types
that implement `Serialize + DeserializeOwned`, or supply your own encoder and decoder.
Implement `Cache` to use another backend.

Every lookup emits an `apollo.platform.cache.lookup` span and records to the
`apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=redis`,
`cache.name`, and `cache.status=hit|miss`.


