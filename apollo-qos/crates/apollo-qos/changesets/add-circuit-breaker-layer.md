---
type: feat
description: add CircuitBreakerLayer for protecting downstream services
---

`CircuitBreakerLayer` wraps a downstream service and stops forwarding
requests when the service is failing, preventing cascading failures.

The circuit opens when either condition is met:

- The failure rate over the last `window_size` requests (at most
  `1000000`) reaches `failure_rate_threshold`, once at least
  `min_requests` have been recorded; or
- `consecutive_failures` consecutive failures occur without an intervening
  success — useful for catching hard failures before a full window fills.

Once open, the circuit stays open for `open_duration`, then allows a single
probe. A successful probe closes the circuit; a failed probe resets the timer.
`open_duration` also bounds the probe: one that has not reported an outcome
within that long counts as failed, so a probe that hangs and is never cancelled
cannot strand the circuit.

A tower `Err` always counts as a failure. A classifier decides which
*successful* responses count as well, which matters for HTTP services that
return error statuses as `Ok`. Use `classifiers::http_server_errors()` to
count 5xx, `classifiers::errors_only()` to count none, or pass any
`Fn(&Response) -> bool`. Classified responses reach the caller unchanged.

A request dropped before the inner service responds also counts as a failure:
a downstream that has stopped responding never errors, so cancellation by an
outer timeout or a departing client is the only signal available. Cancellations
unrelated to the downstream therefore count against it too, which is worth
weighing when sizing `consecutive_failures` and `failure_rate_threshold`.

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
use tower::ServiceBuilder;

let config: CircuitBreakerConfig =
    apollo_configuration::parse_yaml("{}", &Default::default()).unwrap();

let _service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    .layer(CircuitBreakerLayer::new(
        "upstream",
        config,
        classifiers::http_server_errors(),
    ))
    .service(inner);
```

A request an open circuit turns away fails with `CircuitOpen`. It reaches the
caller as the same `BoxError` a failing dependency would produce, so
`is_circuit_open` tells the two apart — searching the whole source chain, so an
adapter that wraps the rejection in an error of its own does not hide it.
`CircuitOpen::retry_after` gives how long the circuit will keep turning requests
away, so a caller can tell its own client when to come back.

```rust
use apollo_qos::circuit_breaker::is_circuit_open;

# fn example(error: &tower::BoxError) {
if is_circuit_open(&**error) {
    // the circuit turned this request away; the dependency was never called
}
# }
```

A caller that only forwards the rejection needs none of this: place this layer
after `apollo_errors::tower_http::ErrorLayer` and the rejection is rendered as
`503 Service Unavailable` with a `Retry-After` header.

Requests are counted on `apollo.qos.circuit_breaker.requests`, tagged with
`apollo.qos.circuit_breaker.name` and an `apollo.qos.circuit_breaker.status`
of `accepted`, `rejected`, or `probe`. The current state is sampled onto the
`apollo.qos.circuit_breaker.state` gauge from a background task, and each
transition counted on `apollo.qos.circuit_breaker.state.transitions`.

Because of that background task, `CircuitBreakerLayer::new` must be called
from within a tokio runtime. Sampling stops once every layer and service built
from it has been dropped, so a circuit removed on a config reload stops
reporting rather than leaving a frozen series behind.
