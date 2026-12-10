# Changelog

All notable changes to **apollo-service-pool** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### introduce apollo-service-pool ([#792](https://github.com/apollographql/apollo-platform-rs/pull/792)) by @BrynCooke

A new platform library crate with `PooledLayer`, a tower layer that makes a cloneable service
`Sync` without a worker task. Where a `Buffer` sends every request through one task,
`PooledLayer` lends each request an idle instance of the service, takes it back once the request
is sent, and clones a new one only when all are busy. Requests run concurrently, and layers
above the pool that clone per request clone only a cheap handle.

```rust
use apollo_service_pool::PooledLayer;
use tower::ServiceBuilder;

let service = ServiceBuilder::new()
    .layer(PooledLayer::new("supergraph", &config.pool))
    .service(supergraph_stack);
```

The optional `max_idle` setting caps the idle instances kept; unset, it is 8 per CPU available
to the process. Each instance is a separate clone, so a limit whose clones keep their own count,
most often a rate limiter, applies per instance: it looks right under light load and lets more
through as load grows. Place such limits above the pool.

Three metrics, labelled with the name passed to `PooledLayer::new`, show whether the pool limits
throughput: `apollo.service_pool.instance.count` (idle and in-use instances),
`apollo.service_pool.acquire.duration` (time making new instances and waiting for them to become
ready) and `apollo.service_pool.instance.dropped` (discarded instances, by reason). Install the
meter provider before building the stack, and rebuild the stack after replacing it.


