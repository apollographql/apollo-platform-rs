---
type: feat
description: keep a circuit breaker's state across service rebuilds
---

A `CircuitBreaker` holds one circuit that any number of layers can share. Create it once from
its settings, when your application starts, and pass a clone to `CircuitBreakerLayer::new` each
time you build the service stack. A circuit that opened through one layer stays open in the
layers that replace it, so rebuilding the stack on a configuration reload no longer closes every
circuit and sends full load back to a failing dependency.

```rust
use apollo_qos::circuit_breaker::{CircuitBreaker, CircuitBreakerLayer, classifiers};

// Once, when the application starts.
let circuit = CircuitBreaker::new(config);

// Each time the service stack is built.
let layer = CircuitBreakerLayer::new("products", circuit.clone(), classifiers::http_server_errors());
```

`CircuitBreakerLayer::new` still accepts the settings themselves, for a circuit that lasts as
long as the layer, so existing code doesn't change.

A circuit's settings are fixed when it is created. To change them, create a new
`CircuitBreaker`, which starts closed.

A circuit's metrics go to the meter provider that was installed when its latest layer was built.
If you install a new provider, build the stack again afterwards so the circuit's metrics keep
being exported. Give every layer that shares a circuit the same name: the circuit reports under
the name of the most recently built one.
