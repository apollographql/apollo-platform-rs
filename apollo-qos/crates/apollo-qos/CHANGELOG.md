# Changelog

All notable changes to **apollo-qos** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.10.0]

### 💥 Breaking Changes

#### circuit-breaker classifiers answer an `Outcome`, which can record nothing for a response ([#653](https://github.com/apollographql/apollo-platform-rs/pull/653)) by @rohan-b99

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


### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.9.0]

### 💥 Breaking Changes

#### a dropped circuit-breaker probe hands the probe to the next request ([#603](https://github.com/apollographql/apollo-platform-rs/pull/603)) by @rohan-b99

When the half-open probe is dropped before the inner service responds, the circuit stays
half-open and the next request becomes the probe without another wait. Anything the
dropped call reports later is ignored. A probe still in flight `open_duration` after
dispatch counts as failed and reopens the circuit.

#### rename the circuit-breaker transition counter, attributes and span event ([#603](https://github.com/apollographql/apollo-platform-rs/pull/603)) by @rohan-b99

Transitions are reported as the `apollo.qos.circuit_breaker.transitions` counter and the
`apollo.qos.circuit_breaker.transition` span event, with `apollo.qos.circuit_breaker.transition.from`
and `apollo.qos.circuit_breaker.transition.to` attributes.



## [0.7.0]

### ✨ Features

#### add CircuitBreakerLayer for protecting downstream services ([#462](https://github.com/apollographql/apollo-platform-rs/pull/462)) by @rohan-b99

`CircuitBreakerLayer` wraps a downstream service and stops forwarding
requests when the service is failing, preventing cascading failures.

The circuit opens when either condition is met:

- The failure rate over the last `window_size` requests (at most
`1000000`) reaches `failure_rate_threshold`, once at least
`min_requests` have been recorded; or
- `consecutive_failures` consecutive failures occur without an intervening
success — useful for catching hard failures before a full window fills.

Once open, the circuit stays open for `open_duration`, then allows a single
probe. A successful probe closes the circuit. Every other end to the trial
reopens the circuit and restarts the timer: a failed probe, one dropped before
it reports, and one still in flight `open_duration` after dispatch. The next
probe therefore follows one `open_duration` later, rather than the slot passing
to whichever request arrives next.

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



## [0.6.0]

### 🐛 Bug Fixes

#### remove redundant clone in test fixture ([#517](https://github.com/apollographql/apollo-platform-rs/pull/517)) by @DMallare



## [0.5.0]

### 💥 Breaking Changes

#### add request and response body read timeout layers ([#485](https://github.com/apollographql/apollo-platform-rs/pull/485)) by @SharkBaitDLS

Adds `RequestBodyReadTimeoutLayer` and `ResponseBodyReadTimeoutLayer` for enforcing read deadlines on HTTP body streams.

Two timeout modes are independently configurable:

- `per_chunk` — resets on each successful chunk received; detects a stream that stalls without fully disconnecting
- `total` — a single deadline for the entire body

When a request body deadline fires, the layer responds immediately with `408 Request Timeout` without involving the inner service. When a response body deadline fires, the error propagates from the body's `poll_frame` to the caller reading it.

Configure via `QosConfig`:

```yaml
request_read_timeout:
  per_chunk: 5s
  total: 60s

response_read_timeout:
  per_chunk: 5s
  total: 30s
```

Or construct layers directly with `Duration` values:

```rust
use apollo_qos::body_read_timeout::{RequestBodyReadTimeoutLayer, ResponseBodyReadTimeoutLayer};
use std::time::Duration;

let request_layer = RequestBodyReadTimeoutLayer::new(
    Some(Duration::from_secs(5)),  // per-chunk deadline
    Some(Duration::from_secs(60)), // total deadline
);

let response_layer = ResponseBodyReadTimeoutLayer::new(
    Some(Duration::from_secs(5)),
    Some(Duration::from_secs(30)),
);
```

**Breaking change:** Two new fields are added to `QosConfig`. Callers that construct `QosConfig` with struct literal syntax must add both fields:

```rust
QosConfig {
    // existing fields ...
    request_read_timeout: None,
    response_read_timeout: None,
}
```

Callers that parse `QosConfig` from YAML are unaffected.


### ✨ Features

#### emit apollo.qos.body.read.timeout counter when a body read deadline fires ([#488](https://github.com/apollographql/apollo-platform-rs/pull/488)) by @SharkBaitDLS

`RequestBodyReadTimeoutLayer` and `ResponseBodyReadTimeoutLayer` now increment an
`apollo.qos.body.read.timeout` counter each time a read deadline terminates a body stream.

The counter carries two attributes:

- `direction`: `"request"` (server-side) or `"response"` (client-side)
- `timeout.type`: `"per_chunk"` or `"total"`



## [0.4.0]

### 💥 Breaking Changes

#### Body size limiting ([#398](https://github.com/apollographql/apollo-platform-rs/pull/398), [#399](https://github.com/apollographql/apollo-platform-rs/pull/399), [#400](https://github.com/apollographql/apollo-platform-rs/pull/400)) by @SharkBaitDLS

`BodySizeLimitLayer` caps the byte size of incoming request bodies, rejecting anything over the limit with `413 Payload Too Large`. Place it after `apollo_errors::tower_http::ErrorLayer` (and after any CORS layer for browser clients):

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::body_size::BodySizeLimitLayer;
use tower::ServiceBuilder;

let service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    .layer(BodySizeLimitLayer::new("server", 1024 * 1024))
    .service(inner);
```

The first argument names the limit and tags the `apollo.platform.qos.limits.requests` counter (`limit.kind = "body_size"`) and the `apollo.qos.body_size_limit` span. Use `"server"` for main incoming request limits, matching the other QoS layers. On rejection, the active tracing span is annotated with `apollo.qos.body_size_limit.exceeded = true`.

`LimitedBody` is the underlying `http_body::Body` wrapper and is available directly in the `body_size` module for custom integrations.

### ✨ Features

#### QoS layer spans ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

`ConcurrencyLimitLayer`, `RateLimitLayer`, and `BodySizeLimitLayer` each open a per-request span (`apollo.qos.concurrency_limit`, `apollo.qos.rate_limit`, and `apollo.qos.body_size_limit` respectively), carrying the layer's name as an attribute. On rejection, each span records an `exceeded = true` attribute so operators can filter rejection traces in tools that don't surface metric-side labels. No outer telemetry layer is required for the spans to appear in traces.



## [0.3.0]

### 💥 Breaking Changes

#### share concurrency limit across service stacks by default ([#342](https://github.com/apollographql/apollo-platform-rs/pull/342)) by @tninesling

`ConcurrencyLimitLayer` now pre-allocates a shared semaphore so that all services built from the
same layer instance share a single pool of permits. Previously, each call to `Layer::layer`
allocated a new independent semaphore.

If you need independent limits for different service stacks, create separate
`ConcurrencyLimitLayer` instances.



## [0.2.0]

### 💥 Breaking Changes

#### allow exempting requests from rate limits ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

`RateLimitLayer` key functions can now return `Option<Key>` or `RateLimitKey::Exempt` to bypass
rate limiting for specific requests. Exempt requests pass through without consuming quota or
recording metrics. This is useful when you have different policies for different request types,
such as unauthenticated vs authenticated users.

## Breaking changes

`RateLimitKey` is now an enum instead of a struct:

```rust
// Before
let key = RateLimitKey::new("client-ip");

// After
let key = RateLimitKey::Key("client-ip".into());
// or use the From impls
let key = RateLimitKey::from("client-ip");
```

`RateLimitKey::as_str()` now returns `Option<&str>` instead of `&str`, returning `None` for
`RateLimitKey::Exempt`:

```rust
// Before
let s: &str = key.as_str();

// After
let s: Option<&str> = key.as_str();
```

The `AsRef<str>` and `AsRef<[u8]>` implementations have been removed. Use `as_str()` instead.

#### add metric counting rate limiting results ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

Introduce the `apollo.platform.qos.limits.requests` metric, a counter with attributes:

- `limit.kind` - `concurrency` or `rate`
- `limit.name` - name of the limit
- `limit.status` - `accepted` or `rejected` based on if the request was rate limited

When creating a `RateLimitLayer` or `ConcurrencyLimitLayer`, you must now provide a scope name:

```rust
let service = ServiceBuilder::new()
    .layer(ConcurrencyLimitLayer::new("server", config.concurrency))
    .layer(RateLimitLayer::new("server", config.rate_limit))
    .service(service);
```

This lets you distinguish between server, client, or any internal limits you might have.

The recommended scope name for your main limits on incoming requests is "server".


### ✨ Features

#### generalize `ConcurrencyLimitLayer` request/response type ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

The `ConcurrencyLimitLayer` previously required the inner service to accept
`http::Request` and return `http::Response`. The implementation doesn't rely
on anything HTTP-specific, so the request and response are now allowed to be
*any* type.



## [0.1.1]

### ✨ Features

#### make the layers themselves cloneable ([#238](https://github.com/apollographql/apollo-platform-rs/pull/238)) by @goto-bus-stop

For use with `axum` routers, the *layer* structures must be `Clone`, not just the tower services. Now, `ConcurrencyLimitLayer` and `RateLimitLayer` implement `Clone`.

#### introduce quality-of-service layers ([#220](https://github.com/apollographql/apollo-platform-rs/pull/220)) by @goto-bus-stop

Introduce the apollo-qos crate, initially providing:

- `TimeoutLayer`, aborting long-running requests
- `ConcurrencyLimitLayer`, protecting your service against excessive overall request volume
- `RateLimitLayer`, preventing abusive request volumes by individual clients

