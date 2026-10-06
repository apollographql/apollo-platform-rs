---
type: feat
description: add a circuit-breaker classifier for rate-limit stores
---

`classifiers::any_store_error()` lets a `CircuitBreakerLayer` protect a rate-limit store such as
`RedisGlobalCheck`. A store response counts as a failure when any of its checks could not be
answered, for example after a timeout, a lost connection or a malformed reply. Quota rejections
are answers from a healthy store and never open the circuit.

```rust
let store = CircuitBreakerLayer::new("rate-limit-store", config, classifiers::any_store_error())
    .layer(RedisGlobalCheck::new(runner, namespace));
let layer = RateLimitLayer::new(state.clone(), store, classes, limits);
```

While the circuit is open, `RateLimitLayer` does not call the store. Every global limit applies
its `on_unavailable` policy instead. On Redis Cluster, a failed slot group applies the policy only
to its own limits. A local fallback is counted separately on each instance, so size it for the
number of instances you run.
