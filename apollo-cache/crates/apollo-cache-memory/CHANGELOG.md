# Changelog

All notable changes to **apollo-cache-memory** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0]

### 💥 Breaking Changes

#### make `InMemoryConfig::limit` non-optional ([#708](https://github.com/apollographql/apollo-platform-rs/pull/708)) by @goto-bus-stop

The `limit` configuration is no longer nullable.

For application developers:
- `InMemoryConfig::limit` is no longer optional. To use its default value, use `InMemoryConfig::default()`.
  The default is taken from the `DEFAULT_LIMIT` type parameter.

  Before:

  ```rust
  let config = InMemoryConfig::<256> { limit: None };
  ```

  After:

  ```rust
  let config = InMemoryConfig::<256>::default();
  ```

For end users:
- The `limit` option in configuration no longer accepts `null`. To use the default value, omit the field entirely.

## [0.2.4]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.2.0]

### ✨ Features

#### new crate apollo-cache-memory — in-memory TinyLFU cache tower layer ([#517](https://github.com/apollographql/apollo-platform-rs/pull/517)) by @DMallare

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
    .cache_in_memory("my_cache", MyCacheConfig { limit: None })
    .service(inner);
```

The request type must implement `Hash + Eq`. The full request value is used as the cache
key, so every input the inner service reads must be part of the request type.

Every lookup emits an `apollo.platform.cache.lookup` span and records to the
`apollo.platform.cache.lookup.duration` histogram, both tagged with `cache.type=memory`,
`cache.name`, and `cache.status=hit|miss`. The current entry count is reported via the
`apollo.platform.cache.memory.size` gauge (polled every 30 seconds).


