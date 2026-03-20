# Changelog

All notable changes to **apollo-opentelemetry-test** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0]

### 💥 Breaking Changes

#### replace `PeriodicReader` with `ManualReader` to fix flaky metrics in tests ([#320](https://github.com/apollographql/apollo-platform-rs/pull/320)) by @BrynCooke

The `PeriodicReader` background thread could fire between the `reset()` and `force_flush()` calls in `collect_metrics()`, causing duplicate metric exports and intermittent test failures.

`ManualReader` collects metrics on demand, eliminating this race condition entirely.


### 🐛 Bug Fixes

#### fix duplicating side-effect in `ctx.metrics()` ([#297](https://github.com/apollographql/apollo-platform-rs/pull/297)) by @goto-bus-stop

Calling `ctx.metrics()` previously added an extra copy of each metric on each subsequent call. Now it no longer creates such duplicates.

#### sort data points for metrics snapshots ([#298](https://github.com/apollographql/apollo-platform-rs/pull/298)) by @goto-bus-stop

`assert_metrics_snapshot!()` produces a list of data points in the snapshot content, but this list
was not ordered deterministically. This could cause nondeterministic test failures when using
metrics with varying attributes. Now, these lists are sorted in an unspecified but consistent way
before being serialized.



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

