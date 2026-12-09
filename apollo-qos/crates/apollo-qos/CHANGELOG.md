# Changelog

All notable changes to **apollo-qos** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.12.0]

### 💥 Breaking Changes

#### the rate limiter reads Tokio time, and RateLimitLayer and RateLimitService lose their clock type parameter ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

The rate limiter now measures refill time with `tokio::time::Instant`, as the circuit breaker
already does. A test can pause and advance Tokio time with `tokio::time::pause` and
`tokio::time::advance` to refill a bucket, instead of waiting on the real clock. Pausing time
needs Tokio's `test-util` feature in your dev-dependencies.

**Migration:** `RateLimitLayer<C, K>` is now `RateLimitLayer<K>`, and `RateLimitService<C, K, S>`
is now `RateLimitService<K, S>`. Code that builds a layer with `RateLimitLayer::new` or
`RateLimitLayer::with_key` and lets the types be inferred compiles unchanged; drop the first type
argument wherever you name either type:

```rust
// Before
let layer: RateLimitLayer<governor::clock::DefaultClock, KeyFromExtension> =
    RateLimitLayer::new("server", config);

// After
let layer: RateLimitLayer<KeyFromExtension> = RateLimitLayer::new("server", config);
```


### 🐛 Bug Fixes

#### reject a rate limit whose refill time is over about 292 years instead of panicking or miscounting ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

A `RateLimitConfig` whose `period` × `limit` came near 584 years made the rate limiter panic in
debug builds and enforce the wrong limit in release builds. Such a configuration now fails
validation with an error on `period` that names both values. Refill times up to about 292 years
work as before.

#### rate limit and circuit breaker configs built in code are validated when the layer is created ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

`RateLimitLayer::new`, `RateLimitLayer::with_key` and `CircuitBreaker::new` now apply the same
validation rules as `ConfigParser` and panic with the validation errors if a config breaks them.
Before, a `RateLimitConfig` or `CircuitBreakerConfig` built or changed in code skipped those rules:
a rate limit with a `period` × `limit` over about 292 years panicked or enforced the wrong limit
on a later request, and a zero `period` panicked without naming the key.

Configs read with `ConfigParser` have already passed validation, so they behave as before.



## [0.11.0]

### 💥 Breaking Changes

#### try a circuit breaker on live traffic with mode measure, per circuit or per request, and report every circuit's mode ([#779](https://github.com/apollographql/apollo-platform-rs/pull/779)) by @rohan-b99

A circuit breaker can now measure instead of enforce, so you can see what it would do before it
turns any traffic away:

```yaml
mode: measure   # the default is enforce
```

A measuring circuit opens, recovers and ramps exactly when an enforcing one would, but lets every
request through. `apollo.qos.circuit_breaker.requests` counts a request it would have rejected as
`rejected`, and one its ramp would have held back as `throttled`, with
`apollo.qos.circuit_breaker.mode=measure`. Those requests do not count towards opening or closing
the circuit, just as an enforcing circuit learns nothing from the requests it rejects.
`apollo.qos.circuit_breaker.state` shows the circuit's state, which is the state an enforcing
circuit would be in.

`CircuitBreaker::set_mode` switches the mode of a running circuit. The circuit keeps its state, and
the new mode applies from the next request: switching an open circuit to `enforce` rejects requests
for the rest of its cooldown. Any other setting change needs a new `CircuitBreaker`, whose circuit
starts closed.

An application can also measure single requests through an enforcing circuit, for example the
requests a caller has marked, without changing the circuit's configuration. A layer built with
`CircuitBreakerLayer::with_call_mode` asks for each request's mode. A request that measures is
forwarded and counted as above, under `mode=measure`, while the circuit keeps enforcing every other
request. Requests that measure do not change when the circuit opens or recovers. Through such a
layer the circuit waits for the protected service to be ready before it rejects a request, rather
than rejecting it at once.

**Dashboards and alerts need updating.** `apollo.qos.circuit_breaker.requests`,
`apollo.qos.circuit_breaker.state`, `apollo.qos.circuit_breaker.transitions` and the
`apollo.qos.circuit_breaker` span now carry `apollo.qos.circuit_breaker.mode`, either `enforce` or
`measure`, so every series these metrics report is new:

- Queries that sum or filter by other attributes keep working. Queries that match the full set of
  attributes need `mode` added.
- Once a circuit measures, its forwarded requests count as `rejected` and `throttled` too. Filter
  alerts and panels on requests actually turned away to `mode=enforce`.
- Filter alerts on `state=open` to `mode=enforce`, so a measuring circuit does not page anyone.
- `apollo.qos.circuit_breaker.requests` and the span carry the mode each request ran in, so a
  circuit that measures some requests reports both `enforce` and `measure`. The state and
  transitions metrics carry the circuit's configured mode.
- When a circuit's mode changes, its state series under the old mode drop to `0` and the
  series under the new mode report the current state, at the next request through each
  layer. No transition is counted.

#### remove the public `MAX_WINDOW_SIZE` constant ([#774](https://github.com/apollographql/apollo-platform-rs/pull/774)) by @rohan-b99

`circuit_breaker::MAX_WINDOW_SIZE` is no longer public. The limit is unchanged: `window_size`
still accepts values up to `1000000`, and a larger value is still rejected with an error that
names the limit.

If your code used the constant, use the value instead:

```rust
// Before
let size = apollo_qos::circuit_breaker::MAX_WINDOW_SIZE;

// After
let size: u32 = 1_000_000;
```


### ✨ Features

#### compare circuit breaker settings across a reload, and read a circuit's state ([#779](https://github.com/apollographql/apollo-platform-rs/pull/779)) by @rohan-b99

To tell whether a reload changed a circuit's settings, compare the old and new
`CircuitBreakerConfig`: it, `RecoveryConfig` and `RampConfig` now implement `PartialEq`.
`recovery.failure_rate_threshold` left out is not equal to the same value written out, even though
it falls back to the circuit's `failure_rate_threshold`. `mode` is compared too: if you switch
modes with `set_mode`, set the old config's `mode` to the new one before comparing.

`CircuitBreaker::state` returns the circuit's current state as a `CircuitState`, and
`CircuitState::as_str` gives the value the state metric reports (`closed`, `open` or `half_open`),
for example to log the state of a circuit you replace.

#### ramp a circuit breaker's traffic back up gradually after it recovers ([#778](https://github.com/apollographql/apollo-platform-rs/pull/778)) by @rohan-b99

A recovering circuit can now let traffic back in a step at a time rather than all at once. Set
`recovery.ramp` to a list of shares and how long each one lasts:

```yaml
recovery:
  ramp:
    steps: [0.05, 0.15, 0.25, 0.40, 0.55, 0.70, 0.85, 1.0]
    step_duration: 30s   # 5% for 30 s, then 15%, ... every request after 210 s
```

The ramp starts with the first request after `open_duration`, which it always admits, and keeps
going after the circuit closes, until it reaches the last step. Trial requests come only from the
share it admits. If the circuit opens again, the ramp is discarded and the next recovery starts it
from the first step. The share is exact: at `0.05`, the circuit admits one request in every 20.

A request the ramp turns away gets a `503 Service Unavailable` with `Retry-After: 1`, carrying the
new `CircuitThrottled` error, with diagnostic code `qos::circuit_throttled`. The ramp can still be
turning requests away after the circuit has closed, so `is_circuit_open` returns `false` for these
requests; use the new `is_circuit_throttled` to detect them. `apollo.qos.circuit_breaker.requests`
counts them with status `throttled`. Dashboards and alerts that sum `rejected` to show all shed
requests need to add `throttled`.

Each step must be greater than `0.0` and at most `1.0`, greater than the one before, and the last
must be `1.0`. `step_duration` must be greater than zero.

#### stop counting circuit breaker outcomes older than max_sample_age ([#774](https://github.com/apollographql/apollo-platform-rs/pull/774)) by @rohan-b99

A circuit breaker can now ignore old evidence. Set `max_sample_age` and an outcome stops counting
towards opening the circuit once it is that old. This matters for a dependency called only a few
times an hour, which until now was judged on failures from long ago:

```yaml
window_size: 100
min_requests: 10
consecutive_failures: 5
max_sample_age: 60s
```

With `max_sample_age` set:

- `min_requests` counts only recent outcomes. If a dependency gets fewer than `min_requests` calls
  within `max_sample_age`, only `consecutive_failures` can open its circuit, so set `min_requests`
  no higher than the calls you expect in that time.
- A run of consecutive failures starts again once its latest failure is `max_sample_age` old. With
  the settings above, a failure every 30 seconds still opens the circuit at the fifth, while four
  failures in the morning and one in the afternoon don't.
- Requests let through to test recovery are not affected.

`max_sample_age` accepts durations from `1ms` up to `24h`. Leaving it out keeps today's
behaviour. Setting it uses about 4 MB more memory at the largest `window_size`.

#### judge a circuit breaker's recovery on several trial requests, with its own threshold ([#774](https://github.com/apollographql/apollo-platform-rs/pull/774)) by @rohan-b99

A recovering circuit can now test the dependency with more than one request. After
`open_duration`, it lets up to `recovery.trials` trial requests through at once and judges
them against a failure-rate threshold. It reopens as soon as enough trials fail to reach the
threshold, and closes as soon as enough succeed that the rest no longer can, without waiting for
every trial to finish:

```yaml
failure_rate_threshold: 0.5
recovery:
  trials: 10   # 5 failed trials reopen the circuit; 6 successful ones close it
```

Recovery uses `failure_rate_threshold` unless you set `recovery.failure_rate_threshold`, which
applies to trial requests only. Set it lower to ask more of a recovering dependency than of a
healthy one:

```yaml
failure_rate_threshold: 0.5     # a healthy circuit opens at 50% failures
recovery:
  trials: 10
  failure_rate_threshold: 0.2   # 2 failed trials reopen it; 9 successful ones close it
```

Each trial takes a slot and keeps it after it reports, so one recovery admits at most
`recovery.trials` requests. A request that arrives while every trial slot is in use is rejected
with `Retry-After: 1`. A trial still in flight `open_duration` after it was sent counts as a
failure. A trial the caller drops, or whose response the classifier ignores, frees its slot for
another request without counting.

`recovery.trials` defaults to `1` and accepts values up to `1000000`. With the default, a single
request decides recovery, as before, and `recovery.failure_rate_threshold` has no effect.

`recovery.failure_rate_threshold` must be above `0` and at most `failure_rate_threshold`. A
higher value would let the circuit close at failure rates that trip it again, so it would keep
opening and closing; such a configuration is rejected with an error that names both values.
Equal values are accepted.

#### keep a circuit breaker's state across service rebuilds ([#773](https://github.com/apollographql/apollo-platform-rs/pull/773)) by @rohan-b99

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

Each layer reports the circuit's metrics under its own name, through the meter provider that was
installed when the layer was built. If you install a new provider, build the stack again
afterwards so the circuit's metrics keep being exported.

While an old and a rebuilt stack both exist, `apollo.qos.circuit_breaker.state` counts the
shared circuit once for each, so it can read above 1. After a request through one stack changes
the circuit's state, the other stack can show the old state until its next request. Once every
service stack built on a circuit is dropped, its state reads 0, even if you keep the
`CircuitBreaker`.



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

