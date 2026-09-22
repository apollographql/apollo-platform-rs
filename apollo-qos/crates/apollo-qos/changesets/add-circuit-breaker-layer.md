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
`open_duration` also bounds the probe: one that has not reported within that
long counts as failed. A probe dropped before it reports resets the timer as
well, without counting as a failure, so the circuit tries again one
`open_duration` later rather than handing the slot to whichever request
arrives next.

A tower `Err` always counts as a failure. A classifier decides which
*successful* responses count as well, which matters for HTTP services that
return error statuses as `Ok`. Use `classifiers::http_server_errors()` to
count 5xx, `classifiers::errors_only()` to count none, or pass any
`Fn(&Response) -> bool`. Classified responses reach the caller unchanged.

A request dropped before the inner service responds does not count. A client
disconnect says nothing about the dependency. Put timeouts inside the breaker
so an expired deadline arrives as an error.

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
use apollo_qos::timeout::TimeoutLayer;
use std::time::Duration;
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
    .layer(TimeoutLayer::new(Duration::from_secs(5)))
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
of `accepted`, `rejected`, or `probe`. Each transition is counted on
`apollo.qos.circuit_breaker.state.transitions`.

The current state is reported on the `apollo.qos.circuit_breaker.state`
up-down counter, which carries a `apollo.qos.circuit_breaker.state` attribute
of `closed`, `half_open`, or `open` and reads `1` for the state the circuit is
in and `0` for the other two. Sum by that attribute to count how many circuits
are in each state. All three read `0` once every layer and service built from
it has been dropped, so a circuit removed on a config reload no longer counts
towards any state.
