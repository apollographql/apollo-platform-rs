---
type: feat
description: let a circuit-breaker classifier record nothing for a response
---

A classifier can now answer one of three outcomes for a successful response: `Outcome::Failure`,
`Outcome::Success`, or `Outcome::Ignored`. An ignored response records nothing, exactly like a
dropped request. A closed circuit adds no sample to its failure rate and keeps its
consecutive-failure count. An ignored half-open probe hands the probe to the next request.
A tower error is still always a failure.

Return an `Outcome` from the classifier closure:

```rust
use apollo_qos::circuit_breaker::{CircuitBreakerLayer, Outcome};

let layer = CircuitBreakerLayer::new("products", config, |res: &http::Response<_>| {
    if res.extensions().get::<ClientAbortedUpload>().is_some() {
        Outcome::Ignored
    } else if res.status().is_server_error() {
        Outcome::Failure
    } else {
        Outcome::Success
    }
});
```

A classifier type can override the new `ClassifyFailure::classify` method instead. Closures
returning `bool` and the ready-made classifiers work as before.

Use `Outcome::Ignored` only when the dependency did not decide the response. For example, the
client aborted a request body part way, or a cache answered without calling the dependency.
Never use it to hide a dependency failure.
