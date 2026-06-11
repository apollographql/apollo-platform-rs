# Changelog

All notable changes to **apollo-qos** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.0]

### 💥 Breaking Changes

#### tag body size limit rejections with metrics and a span attribute ([#400](https://github.com/apollographql/apollo-platform-rs/pull/400)) by @SharkBaitDLS

`BodySizeLimitLayer` and `BodySizeLimitService` now record observability
signals on every request:

- The shared `apollo.platform.qos.limits.requests` counter is incremented
with `limit.kind = "body_size"`, `limit.name = <name>`, and
`limit.status = "accepted"` or `"rejected"`. This is the same counter used
by the rate limit and concurrency limit layers.
- On rejection, the active tracing span is annotated with
`apollo.qos.body_size_limit.exceeded = true`, so an operator can correlate
individual rejections with distributed traces when one is sampled.

**Migration:** `BodySizeLimitLayer::new` now takes a `name` argument used to
tag the metric. The recommended name for limiting incoming network requests
is `"server"`, matching the other QoS layers. Distinct names let operators
distinguish between multiple body-size-limited services in the same process.

```rust
// Before
let layer = BodySizeLimitLayer::new(1024 * 1024);

// After
let layer = BodySizeLimitLayer::new("server", 1024 * 1024);
```

#### add tower layer that rejects oversized request bodies with 413 ([#399](https://github.com/apollographql/apollo-platform-rs/pull/399)) by @SharkBaitDLS

`BodySizeLimitLayer` and `BodySizeLimitService` cap the byte size of incoming
request bodies and reject anything over the limit with `413 Payload Too Large`.

The layer wraps the request body in a byte-counting wrapper and short-circuits
the response future the moment the configured threshold is crossed, without
requiring the inner service or any downstream reader to observe and propagate
a body-size error. The inner service's result is discarded once the threshold
is crossed.

```rust
use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::body_size::BodySizeLimitLayer;
use tower::ServiceBuilder;

let _service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    // Reject any request whose body exceeds 1 MiB.
    .layer(BodySizeLimitLayer::new(1024 * 1024))
    .service(inner);
```

The layer must be placed after `apollo_errors::tower_http::ErrorLayer` so the
rejection is formatted into a response, and after any CORS layer if you have
web browser clients.


### ✨ Features

#### ConcurrencyLimitLayer emits its own apollo.qos.concurrency_limit span ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

`ConcurrencyLimitLayer` now opens an `apollo.qos.concurrency_limit` span per
request, carrying an `apollo.qos.concurrency_limit.name` attribute set to
the service instance name supplied at construction.

The span is self-contained — no outer telemetry layer is required for it
to appear in traces, and a request that is never polled emits no span.

#### mark rate-limit rejection spans with apollo.qos.rate_limit.exceeded = true ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

The `apollo.qos.rate_limit` span now carries
`apollo.qos.rate_limit.exceeded = true` on rejection, matching the
existing `apollo.qos.body_size_limit.exceeded` and
`apollo.qos.concurrency_limit.exceeded` patterns. Operators can filter
rejection traces in tools that don't surface metric-side labels.

#### RateLimitLayer emits its own apollo.qos.rate_limit span ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

`RateLimitLayer` now opens an `apollo.qos.rate_limit` span per request,
carrying an `apollo.qos.rate_limit.name` attribute set to the service
instance name supplied at construction.

The span is self-contained — no outer telemetry layer is required for it
to appear in traces, and a request that is never polled emits no span.

#### mark concurrency-limit rejection spans with apollo.qos.concurrency_limit.exceeded = true ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

The `apollo.qos.concurrency_limit` span now carries
`apollo.qos.concurrency_limit.exceeded = true` on rejection, matching
the existing `apollo.qos.body_size_limit.exceeded` pattern. Operators
can filter rejection traces in tools that don't surface metric-side
labels.

#### BodySizeLimitLayer emits its own apollo.qos.body_size_limit span ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

`BodySizeLimitLayer` now opens an `apollo.qos.body_size_limit` span per
request, carrying an `apollo.qos.body_size_limit.name` attribute set to the
service instance name supplied at construction. On rejection the span
additionally records `apollo.qos.body_size_limit.exceeded = true`, so
operators can filter rejection traces in tools that don't surface
metric-side labels.

The span is self-contained — no outer telemetry layer is required for the
attributes to land, and a request that is never polled emits no span.

#### introduce body size limiting newtype wrapper ([#398](https://github.com/apollographql/apollo-platform-rs/pull/398)) by @SharkBaitDLS

A new `body_size` module exposes `LimitedBody`, a public `http_body::Body`
wrapper that counts bytes as frames are polled and signals an enclosing
service through a `BodyLimitObserver` the moment a configured byte threshold
is crossed.

`LimitedBody` is the building block used to short-circuit oversized request
bodies with `413 Payload Too Large` without requiring downstream services
to observe and propagate any error. The matching tower `Layer`/`Service`
will be added in a follow-up release.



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


