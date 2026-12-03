---
type: feat
description: introduce apollo-service-pool
---

A new platform library crate with `PooledLayer`, a tower layer for services that are expensive
to clone. Many tower layers clone the service beneath them on every request; beneath
`PooledLayer` that clone is cheap, because each request borrows an idle instance of the service
and returns it as soon as the request is sent. A new instance is made only when every kept
instance is busy. Requests still run concurrently and readiness still comes from the service
beneath, unlike with a `Buffer`, which sends every request through one worker task.

```rust
use apollo_service_pool::PooledLayer;
use tower::ServiceBuilder;

let service = ServiceBuilder::new()
    .layer(PooledLayer::new("supergraph", &config.pool))
    .service(supergraph_stack);
```

The optional `max_idle` setting caps how many idle instances the pool keeps; when it is unset,
the pool keeps 8 for each CPU available to the process. Each instance is a separate clone of the
service, so place any limit whose clones each keep their own count above the pool; the crate
documentation lists which services are safe to pool.

Three metrics, labelled with the name given to `PooledLayer::new`, show whether the pool is
limiting throughput: `apollo.service_pool.instance.count` (idle and in-use instances),
`apollo.service_pool.acquire.duration` (time spent making a new instance and waiting for an
instance to become ready) and `apollo.service_pool.instance.dropped` (instances discarded, by
reason). Metrics go to the meter provider installed when the layer wraps a service, so install
the provider before building the stack, and build the stack again after replacing it.
