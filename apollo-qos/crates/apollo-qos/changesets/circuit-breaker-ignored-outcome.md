---
type: feat!
description: circuit-breaker classifiers answer an `Outcome`, which can record nothing for a response
---

A classifier now answers one of three outcomes for a response from the inner service:
`Outcome::Failure`, `Outcome::Success` or `Outcome::Ignored`. An ignored response records
nothing, exactly like a dropped request. A closed circuit adds no sample to its failure rate and
keeps its consecutive-failure count. An ignored half-open probe hands the probe to the next
request. A tower error is still always a failure.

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

Use `Outcome::Ignored` only when the dependency did not decide the response. For example, the
client aborted a request body part way, or a cache answered without calling the dependency.
Never use it to hide a dependency failure.

**Migration:** classifiers now return an `Outcome` instead of a `bool`. Replace `true` with
`Outcome::Failure` and `false` with `Outcome::Success`:

```rust
// Before
CircuitBreakerLayer::new("products", config, |res: &http::Response<_>| res.status() == 503)

// After
CircuitBreakerLayer::new("products", config, |res: &http::Response<_>| {
    if res.status() == 503 { Outcome::Failure } else { Outcome::Success }
})
```

The `ClassifyFailure` trait is renamed `ClassifyResponse`, and a hand-written classifier type
implements `classify` instead of `is_failure`:

```rust
// Before
impl<B> ClassifyFailure<http::Response<B>> for Teapot {
    fn is_failure(&self, res: &http::Response<B>) -> bool {
        res.status() == 418
    }
}

// After
impl<B> ClassifyResponse<http::Response<B>> for Teapot {
    fn classify(&self, res: &http::Response<B>) -> Outcome {
        if res.status() == 418 { Outcome::Failure } else { Outcome::Success }
    }
}
```

`classifiers::http_server_errors()` and `classifiers::errors_only()` are unchanged for callers.
