# Changelog

All notable changes to **apollo-opentelemetry-test** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.8.0]

### ✨ Features

#### hide a histogram's recorded values in metric snapshots with TelemetryContextBuilder::redact_values ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

`TelemetryContext::builder().redact_values("http.client.request.duration")` makes
`assert_metrics_snapshot!` show `"[redacted]"` for that histogram's `sum`, `min`, `max` and
`bucket_counts`, while still showing its `count`, bounds and attributes. Use it for a histogram
whose values depend on wall-clock time, such as a request duration in a test that talks over a
real socket.



## [0.7.0]

### 💥 Breaking Changes

#### update opentelemetry dependencies to 0.33 ([#645](https://github.com/apollographql/apollo-platform-rs/pull/645)) by @rohan-b99

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-appender-log` and
`opentelemetry-appender-tracing` to 0.33. `TelemetryContext` returns
OpenTelemetry SDK span, log and metric data, so tests must use `opentelemetry`
0.33 as well.


### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.5.1]

### 🔧 Other Changes

#### bump opentelemetry dependencies to 0.32 ([#489](https://github.com/apollographql/apollo-platform-rs/pull/489)) by @BrynCooke

Upgrades `opentelemetry` and `opentelemetry_sdk` to their latest releases.



## [0.5.0]

### 💥 Breaking Changes

#### format span status without debug noise ([#371](https://github.com/apollographql/apollo-platform-rs/pull/371)) by @BrynCooke

The `status` field in serialized spans previously used Rust's `Debug` format, producing output like `Error { description: "..." }`. It now produces clean, human-readable strings: `"Unset"`, `"Ok"`, `"Error"`, or `"Error: <description>"`.

Migration: if you have snapshot tests asserting on serialized span output, update expected `status` values to match the new format.


### ✨ Features

#### assert an attribute is absent with `!"key"` in `assert_metric!`, `assert_span!`, `assert_log!`, and `assert_log_contains!` ([#428](https://github.com/apollographql/apollo-platform-rs/pull/428)) by @BrynCooke

The assertion macros can now assert that a named attribute is absent from the
matched data point, span, or log record. Prefix the key with `!`; absence
matchers mix freely with the existing `"key" = value` presence matchers in a
single call:

```rust
use apollo_opentelemetry_test::{TelemetryContext, assert_metric};

let ctx = TelemetryContext::new();
// ...record a metric with `server.address` but no `server.port`...

assert_metric!(
    ctx,
    "http.client.request.duration",
    "server.address" = "/var/run/app.sock",
    !"server.port",
);
```

A data point matches when it carries every `=` attribute and omits every `!`
attribute. A failed absence assertion names the value it found, e.g.
`server.port: expected absent, got I64(8080)`.


### 🐛 Bug Fixes

#### include actual status in assert_span! errors ([#321](https://github.com/apollographql/apollo-platform-rs/pull/321)) by @goto-bus-stop

`assert_span!` now prints the actual span status when a status assertion fails, instead of just saying it's "wrong".



## [0.4.0]

### ✨ Features

#### add `tracing` bridge to test telemetry infrastructure ([#349](https://github.com/apollographql/apollo-platform-rs/pull/349)) by @BrynCooke

The test harness now installs an `opentelemetry-appender-tracing` bridge alongside the existing `log` bridge. Both route through `TestScopedLoggerProvider`, so logs emitted via `tracing::` macros are captured by whichever `TelemetryContext` is active on the current thread.

#### assert status in `assert_span!` ([#348](https://github.com/apollographql/apollo-platform-rs/pull/348)) by @goto-bus-stop

Adds span status checking to the `assert_span!` macro. The `status =` argument takes a pattern that the status must match,
similar to the Rust built-in `matches!()` macro. This lets you match on status alone or optionally check error descriptions.

```rust
assert_span!(ctx, "db.client.operation.duration", status = Status::Ok);
assert_span!(ctx, "db.client.operation.duration", kind = SpanKind::Client, status = Status::Error { .. });
assert_span!(ctx,
    "db.client.operation.duration",
    status = Status::Error { description } if description.contains("timeout"),
    "db.operation.name" = "HGET",
);
```

#### support asserting metric values in `assert_metric!` ([#335](https://github.com/apollographql/apollo-platform-rs/pull/335)) by @goto-bus-stop

Adds an optional parameter to `assert_metric!` that asserts the value of
the metric if one is found that has the expected attributes.

```rust
// For counters and gauges...
assert_metric!(cx, "power", value: 9000);
assert_metric!(cx,
    "http.server.active_requests",
    value: 123,
    "http.request.method" = "GET",
);
```

Histograms don't have a single value, so you have to specify if you want
to assert the number of measurements (`count`) or the sum of the measurements
(`sum`):

```rust
assert_metric!(cx, "my.app.histogram", count: 6 /*, optional attrs */);
assert_metric!(cx, "my.app.histogram", sum: 7);
```


### 🐛 Bug Fixes

#### fix `assert_span!` when multiple spans have the same name ([#347](https://github.com/apollographql/apollo-platform-rs/pull/347)) by @goto-bus-stop

Previously, `assert_span!` would only check the attributes and kind of the *first* span with a matching name.
If multiple spans with the same name but different attributes were emitted, only one could be asserted against.

Now, `assert_span!` will pass if *any* span passes the constraints.



## [0.3.0]

### 🐛 Bug Fixes

#### replace `PeriodicReader` with `ManualReader` to fix flaky metrics in tests ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

The `PeriodicReader` background thread could fire between the `reset()` and `force_flush()` calls in `collect_metrics()`, causing duplicate metric exports and intermittent test failures.

`ManualReader` collects metrics on demand, eliminating this race condition entirely.

#### sort data points for metrics snapshots ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

`assert_metrics_snapshot!()` produces a list of data points in the snapshot content, but this list
was not ordered deterministically. This could cause nondeterministic test failures when using
metrics with varying attributes. Now, these lists are sorted in an unspecified but consistent way
before being serialized.

#### fix duplicating side-effect in `ctx.metrics()` ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

Calling `ctx.metrics()` previously added an extra copy of each metric on each subsequent call. Now it no longer creates such duplicates.



## [0.2.0]

### 💥 Breaking Changes

#### add builder pattern for TelemetryContext with metric view support ([#291](https://github.com/apollographql/apollo-platform-rs/pull/291)) by @BrynCooke

Introduces `TelemetryContext::builder()` for configuring test telemetry with
custom metric views. Views allow renaming metrics, changing aggregations,
filtering attributes, or dropping metrics entirely during tests.

**Breaking change:** `TelemetryContext::with_stdout()` and `TelemetryContext::with_buffer()`
have been removed. Use the builder pattern instead:

```rust
// Before
let ctx = TelemetryContext::with_stdout();

// After
let ctx = TelemetryContext::builder().with_stdout().build();
```

Builder with views:

```rust
let ctx = TelemetryContext::builder()
    .with_view(|instrument: &Instrument| {
        if instrument.name() == "internal.counter" {
            Some(StreamBuilder::default().with_name("public.counter").build().unwrap())
        } else {
            None
        }
    })
    .with_stdout()
    .build();
```


### 🐛 Bug Fixes

#### resolve nested executor panic when used with wiremock ([#293](https://github.com/apollographql/apollo-platform-rs/pull/293)) by @BrynCooke

Replaces `SimpleLogProcessor` with a custom `SyncLogProcessor` that avoids
using `futures_executor::block_on()`. This fixes panics that occurred when
`TelemetryContext` was used alongside libraries like wiremock that also
use `block_on()` internally, since `futures_executor` doesn't allow nested
`block_on()` calls.



## [0.1.1]

### ✨ Features

#### Initial release

Initial release supporting unit testing for logging, metrics and tracing. See the rust docs for usage.

