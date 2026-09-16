# Changelog

All notable changes to **apollo-qos** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

