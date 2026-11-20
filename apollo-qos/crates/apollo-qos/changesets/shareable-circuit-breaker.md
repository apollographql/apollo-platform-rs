---
type: feat
description: keep a circuit breaker's state across service rebuilds
---

A `CircuitBreaker` holds one circuit that any number of layers can share. Create it once, when
your application starts, and build a layer from it each time you build the service stack. A
circuit that opened through one layer stays open in the layers that replace it, so rebuilding
the stack on a configuration reload no longer closes every circuit and sends full load back to a
failing dependency.

```rust
use apollo_qos::circuit_breaker::{CircuitBreaker, classifiers};

// Once, when the application starts.
let circuit = CircuitBreaker::new("products", config);

// Each time the service stack is built.
let layer = circuit.layer(classifiers::http_server_errors());

// After installing a new global meter provider.
circuit.rebind_metrics();
```

A circuit's settings are fixed when it is created. To change them, create a new
`CircuitBreaker`, which starts closed.

A circuit's metrics go to the meter provider that was installed when it was created. After
installing a new provider, call `rebind_metrics` on each circuit you keep; otherwise its metrics
stop being exported once the old provider shuts down.

`CircuitBreakerLayer::new` works as before, with a circuit that lasts as long as the layer.
