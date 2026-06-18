---
type: feat
description: add CircuitBreakerLayer for protecting downstream services
---

`CircuitBreakerLayer` wraps a downstream service and stops forwarding
requests when the service is failing, preventing cascading failures.

The circuit opens when either condition is met:

- The failure rate over the sliding window exceeds `failure_rate_threshold`
  (once at least `min_requests` have been recorded); or
- `consecutive_failures` consecutive failures occur without an intervening
  success — useful for catching hard failures before a full window fills.

Once open, the circuit stays open for `open_duration`, then allows a single
probe. A successful probe closes the circuit; a failed probe resets the timer.

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer};
use tower::ServiceBuilder;

let config: CircuitBreakerConfig =
    apollo_configuration::parse_yaml("{}", &Default::default()).unwrap();

let _service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    .layer(CircuitBreakerLayer::new("upstream", config))
    .service(inner);
```

Place this layer after `apollo_errors::tower_http::ErrorLayer` so open-circuit
rejections (`503 Service Unavailable`) are rendered into HTTP responses.
