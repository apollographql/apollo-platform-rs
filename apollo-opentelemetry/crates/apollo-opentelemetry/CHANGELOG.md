# Changelog

All notable changes to **apollo-opentelemetry** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.14.1]

### 🐛 Bug Fixes

#### depend on opentelemetry-aws 0.21 so applications can use OpenTelemetry 0.33.0 ([#813](https://github.com/apollographql/apollo-platform-rs/pull/813)) by @BrynCooke

`opentelemetry-aws` 0.22 requires OpenTelemetry 0.33.1, which loses trace IDs read from
request headers (see the pin to 0.33.0 in this release). The X-Ray propagator behaves the same on
0.21.

#### pin OpenTelemetry to 0.33.0 so trace IDs read from request headers are kept ([#813](https://github.com/apollographql/apollo-platform-rs/pull/813)) by @BrynCooke

`opentelemetry_sdk` 0.33.1 gives a span a new random trace ID when its parent has a trace ID but
no span ID, which is what a propagator builds from a trace ID in a request header. This release
requires `opentelemetry` and `opentelemetry_sdk` `=0.33.0`, so your application must use 0.33.0
as well. The pin will be relaxed once an OpenTelemetry release includes the upstream fix
([open-telemetry/opentelemetry-rust#3789](https://github.com/open-telemetry/opentelemetry-rust/issues/3789)).



## [0.14.0]

### 💥 Breaking Changes

#### duration histograms and the export rate limiter read Tokio time; metrics::Clock and the with_clock APIs are removed ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

`RecordDurationGuard` and `HistogramExt::record_duration_on_drop` now measure elapsed time with
`tokio::time::Instant`, and so does the rate limiter that caps exported logs and spans. In a test,
`tokio::time::pause` and `tokio::time::advance` control the durations these record. Outside a Tokio
runtime they read the system's monotonic clock.

A telemetry pipeline built from configuration has one export rate limiter, shared by every thread
that emits through it. If a test pauses and advances Tokio time and emits through that pipeline,
logs and spans emitted on threads that read the real clock can be dropped until real time catches
up. Tests that capture telemetry with `apollo-opentelemetry-test`'s `TelemetryContext` don't go
through the export rate limiter and aren't affected.

**Migration:** `apollo_opentelemetry::metrics::Clock`, `RecordDurationGuard::with_clock` and
`HistogramExt::record_duration_on_drop_with_clock` are removed. Use `RecordDurationGuard::new` or
`record_duration_on_drop`, and in tests replace `Clock::mock()` and `Mock::increment` with a
`#[tokio::test(start_paused = true)]` test and `tokio::time::advance`. Both need Tokio's
`test-util` feature in your dev-dependencies:

```rust
#[tokio::test(start_paused = true)]
async fn records_the_elapsed_time() {
    let _guard = histogram.record_duration_on_drop([]);
    tokio::time::advance(Duration::from_millis(500)).await;
    // the guard records 0.5 s when dropped
}
```

A test whose code waits on real I/O, such as a socket, can't pause time: Tokio would skip ahead to
the next timer while the I/O is pending. Hide the recorded values in its metric snapshots with
`apollo-opentelemetry-test`'s `TelemetryContextBuilder::redact_values` instead.



## [0.13.0]

### ✨ Features

#### log a WARN when an exporter starts failing to send spans or logs ([#731](https://github.com/apollographql/apollo-platform-rs/pull/731)) by @BrynCooke

When an exporter starts failing to send spans or log records, a WARN now names the exporter, its
endpoint and the error:

```
otlp_http span export failed (endpoint ****/v1/traces): <error reported by the exporter>; further failures are counted in otel.sdk.exporter.span.exported until an export succeeds
```

Until now a failed export showed up only in the `error.type` attribute of the
`otel.sdk.exporter.span.exported` and `otel.sdk.exporter.log.exported` metrics, so an unreachable
collector, a rejected API key and a TLS error all looked the same.

The logged endpoint shows only its path and the names of its query parameters. The scheme, host,
port, username, password, query values and fragment are replaced with `****`, so credentials in a
configured URL stay out of the log.

An outage logs two lines, however many spans or batches fail during it: the WARN at the first
failure, and an INFO line such as `otlp_http span export recovered (endpoint ****/v1/traces)` at the
next successful export. The metrics still count every failure.

These lines use the `log` target `apollo_opentelemetry::export_failure` and reach the `log` logger
your application installs, such as `env_logger`. If you send `log` or `tracing` records into
OpenTelemetry with `with_log_bridge()` or `with_tracing_bridge()`, these lines are left out of it,
because a failing export pipeline can't reliably report its own failure. Watch the
`error.type` attribute of the export metrics instead.

**New metric series:** exporters behind a `simple` processor, and the `console` exporter behind a
`batch` processor, now report the `otel.sdk.exporter.*` metrics like every other exporter.
Dashboards that aggregate these metrics will see series from those exporters for the first time.



## [0.12.2]

### 🐛 Bug Fixes

#### set an error span status for results whose error type doesn't implement Display ([#720](https://github.com/apollographql/apollo-platform-rs/pull/720)) by @BrynCooke

`#[traced]` functions and `span!` closures or async blocks that return a `Result` whose error
type doesn't implement `Display` now set the span status to `Error` on `Err`, without a
description. Previously such an `Err` left the span status unset, and a `#[traced]` function
whose body only returned `Ok(..)` failed to compile.

Errors that implement `Display` still use their message as the status description.

#### build with no features or any single exporter feature ([#720](https://github.com/apollographql/apollo-platform-rs/pull/720)) by @BrynCooke

The crate now builds with `default-features = false`, with no features or with any single
exporter feature (`otlp`, `honeycomb`, `new-relic`, `grafana-cloud`, `datadog`,
`datadog-otlp`). Previously the always-compiled console exporter needed an import that was only
enabled by the exporter features.

This affects consumers who select features explicitly; the default set enables enough to hide it.



## [0.12.0]

### 💥 Breaking Changes

#### update opentelemetry dependencies to 0.33 ([#645](https://github.com/apollographql/apollo-platform-rs/pull/645)) by @rohan-b99

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`,
`opentelemetry-http`, `opentelemetry-appender-log`,
`opentelemetry-appender-tracing` and `opentelemetry-semantic-conventions` to
0.33, and `opentelemetry-aws` to 0.21. `TelemetryBuilder` accepts and returns
OpenTelemetry SDK types, so applications must move their own `opentelemetry`
dependencies to 0.33 at the same time.

**Exporter behavior.** OTLP exporters built from configuration change as follows:

- Exports that fail with an error the OTLP specification marks as retryable
(for HTTP: 429, 502, 503 and 504) are retried up to 3 times with exponential
backoff and jitter.
- OTLP/HTTP request bodies over 64 MiB are dropped without being sent.
- OTLP/HTTP response bodies are read up to 4 MiB. A larger response fails the
export.

**Exporters you build yourself.** If you build an `opentelemetry_otlp` exporter
and pass it to `TelemetryBuilder`, these upstream changes also apply:

- gRPC endpoints without a scheme, such as `collector:4317`, now use `https://`.
Set `OTEL_EXPORTER_OTLP_INSECURE=true` or write the scheme explicitly to keep
plaintext.
- An invalid OTLP endpoint environment variable makes building the exporter
fail. Previously it fell back to another endpoint or to localhost. Empty
endpoint variables are treated as unset.
- Use `.with_retry_policy(RetryPolicy::disabled())` to turn off retries.

See the [opentelemetry-otlp 0.33 changelog](https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-otlp-0.33.0/opentelemetry-otlp/CHANGELOG.md)
for the remaining API changes.


### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.10.1]

### 🐛 Bug Fixes

#### hide OTLP exporter headers in configuration errors ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Configuration error snippets now show `[REDACTED]` for invalid OTLP exporter
`headers_list` entries, protecting credentials included in headers.



## [0.10.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate, along with `apollo-opentelemetry-macros`, is now licensed under MIT
instead of the Elastic License 2.0.



## [0.9.0]

### ✨ Features

#### add PollGuard/GaugeExt::poll for periodic gauge reporting ([#516](https://github.com/apollographql/apollo-platform-rs/pull/516)) by @DMallare

Adds `GaugeExt::poll`, a new RAII guard in `metrics` for state that must be
sampled periodically rather than recorded at a single point in time (cache
entry counts, connection pool sizes, and similar). It spawns a background
task that calls a callback on a fixed interval, passing a `GaugeObserver` the
callback can use to report one or more attribute combinations per tick:

```rust
use std::time::Duration;
use apollo_opentelemetry::metrics::GaugeExt;

let _guard = meter
    .i64_gauge("apollo.router.cache.size")
    .build()
    .poll(Duration::from_secs(5), move |observer| {
        observer.observe(memory_count.load(Ordering::Relaxed), &[KeyValue::new("type", "memory")]);
        observer.observe(redis_count.load(Ordering::Relaxed), &[KeyValue::new("type", "redis")]);
    });
```

Prefer this over `ObservableGauge` when the sampled state belongs to something
that may be dropped before the meter provider is. Dropping the returned
`PollGuard` releases the callback immediately.

Call `PollGuard::shutdown().await` when the caller needs a guarantee that no
further callback invocations will occur once it returns.



## [0.8.1]

### 🔧 Other Changes

#### bump opentelemetry dependencies to 0.32 and trim default features ([#489](https://github.com/apollographql/apollo-platform-rs/pull/489)) by @BrynCooke

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`,
`opentelemetry-http`, `opentelemetry-semantic-conventions`, `opentelemetry-aws`,
`opentelemetry-datadog`, and `tracing-opentelemetry` to their latest releases, and
disables default features on the crates that don't need them. `opentelemetry-otlp`
now enables `tls-aws-lc` explicitly so the OTLP exporter's TLS backend matches the
`aws-lc-rs` crypto provider already used elsewhere in the workspace.



## [0.8.0]

### ✨ Features

#### expose TracedFuture::new constructor and TracedFutureExt::traced combinator ([#413](https://github.com/apollographql/apollo-platform-rs/pull/413)) by @SharkBaitDLS

`TracedFuture` now has a public constructor, and any future can be wrapped
directly via the new `TracedFutureExt::traced` extension trait. Both forms
create the span lazily on first poll, so a future that is dropped before
being polled emits no span.

```rust
use apollo_opentelemetry::tower::TracedFutureExt;
use opentelemetry::trace::SpanBuilder;

let result = some_future
    .traced(scope, SpanBuilder::from_name("work"))
    .await;
```

This is the recommended way for tower layers to wrap their own response
futures with a span without forcing callers to compose a separate
`TracedLayer` through `ServiceBuilder`.


## [0.7.0]

### 💥 Breaking Changes

#### add `MakeSpan` trait and simplify `traced` generic signature ([#368](https://github.com/apollographql/apollo-platform-rs/pull/368)) by @BrynCooke

`ServiceBuilderExt::traced` now accepts any `MakeSpan<Req>` implementation, not
just closures. Use a named struct when you need to carry configuration into span
creation or compose layers in a context where closures can't be named as types.

Closures continue to work unchanged — the blanket impl covers all
`Fn(&Req) -> SpanBuilder`.

**Breaking change:** code that explicitly turbofish `::traced::<F, Req>(...)` must
be updated to `::traced::<F>(...)`. Code that passes a closure without turbofishing
is unaffected.



## [0.6.0]

### 💥 Breaking Changes

#### ext trait methods now take `&self` instead of consuming `self` ([#341](https://github.com/apollographql/apollo-platform-rs/pull/341)) by @BrynCooke

`HistogramExt`, `CounterExt`, and `UpDownCounterExt` methods now borrow
the instrument instead of consuming it, allowing the instrument to remain
usable while a guard is alive and enabling multiple guards to be created
from the same instrument.

Migration: remove any `.clone()` calls added to work around the previous
ownership requirement. Calls via fully-qualified syntax
(`HistogramExt::record_on_drop(histogram, ...)`) must be updated to
pass a reference instead.


### ✨ Features

#### add `experimental-code-location` feature flag for code location attributes on log records ([#349](https://github.com/apollographql/apollo-platform-rs/pull/349)) by @BrynCooke

Enable the `experimental-code-location` feature to include the source file, line number, and module path on log records:

```toml
apollo-opentelemetry = { version = "...", features = ["experimental-code-location"] }
```

When enabled, log records emitted via `log::` or `tracing::` macros will carry code location attributes, which appear in the pretty-printed stdout exporter as a `module::path` before the message and a `file.rs:line` suffix.

This feature is opt-in because it relies on `experimental_metadata_attributes` in the upstream `opentelemetry-appender-log` and `opentelemetry-appender-tracing` crates, which the OpenTelemetry project considers experimental and may change in a future release.

#### add `FutureExt::with_guard` for tying guard lifetime to a future ([#340](https://github.com/apollographql/apollo-platform-rs/pull/340)) by @BrynCooke

`FutureExt::with_guard` attaches a guard to a future so it is dropped when the future resolves
or is cancelled. Import `FutureExt` from `apollo_opentelemetry::metrics` and call `with_guard`
on any future:

```rust
use apollo_opentelemetry::metrics::{FutureExt, UpDownCounterExt};

async fn handle(active: UpDownCounter<i64>, req: Request) -> Response {
    // Guard is dropped when process() resolves, or immediately if this future is cancelled.
    process(req).with_guard(active.track([])).await
}
```

#### add headers_list to OTLP HTTP and gRPC exporter configs ([#339](https://github.com/apollographql/apollo-platform-rs/pull/339)) by @BrynCooke

OTLP HTTP and gRPC exporters now support a `headers_list` field as an alternative way to specify
headers. This accepts a comma-separated list of `name=value` pairs with percent-encoded values,
matching the format used by OpenTelemetry environment variables such as `OTEL_EXPORTER_OTLP_HEADERS`.

Example:

```yaml
tracer_provider:
  processors:
    - batch:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
            headers_list: "api-key=abc123,x-tenant=my-org"
```

When both `headers` and `headers_list` are specified, `headers` takes priority on duplicate keys.

#### add `TrackGuard::set` for transitioning between named counter states ([#338](https://github.com/apollographql/apollo-platform-rs/pull/338)) by @BrynCooke

`TrackGuard::set` moves an up-down counter from one attribute set to
another by decrementing the current attributes and incrementing the new ones.
This makes it easy to track state transitions (e.g. `idle` → `active`) without
manually managing counter increments and decrements.

#### add temporality_preference to OTLP exporter config ([#337](https://github.com/apollographql/apollo-platform-rs/pull/337)) by @BrynCooke

OTLP HTTP and gRPC exporters now support `temporality_preference`, which controls whether metrics are exported as `cumulative`, `delta`, or `low_memory` temporality. Defaults to `cumulative` per the OTLP specification.

```yaml
meter_provider:
  readers:
    - periodic:
        exporter:
          otlp_http:
            endpoint: http://localhost:4318
            temporality_preference: delta
```

#### add RAII metric recording helpers in `metrics` module ([#330](https://github.com/apollographql/apollo-platform-rs/pull/330)) by @BrynCooke

Adds `apollo_opentelemetry::metrics` with helpers that ensure metrics are always recorded when a scope exits — including on future cancellation. Attributes that are only known after the operation (e.g. status codes, error types) can be added at any point before drop via `set`.

- Track concurrent operations: increment on entry, decrement automatically on exit
- Record a counter value on exit, with the ability to update or cancel it beforehand
- Record elapsed duration on exit, with optional cancellation and late attribute setting
- Record a histogram value on exit, with the ability to update or cancel it beforehand

```rust
async fn handle_request(
    active_requests: UpDownCounter<i64>,
    duration: Histogram<f64>,
    response_body_size: Histogram<f64>,
) {
    let _active = active_requests.track([]);
    let mut timer = duration.record_duration_on_drop([KeyValue::new("http.method", "GET")]);
    let mut size = response_body_size.record_on_drop(0.0, []);

    // ... handle request ...

    // Outcome attributes set after the fact — recorded correctly even if cancelled
    timer.set(KeyValue::new("http.status", 200_i64));
    size.value(1024.0);
}
```



## [0.5.0]

### 💥 Breaking Changes

#### scope in span! is now a named keyword argument ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

The `scope:` parameter in the `span!` macro is now a named keyword argument
instead of a positional first argument, consistent with `parent:` and `kind:`.

**Before:**

```rust
span!(my_scope, "name", kind: SpanKind::Server, || { ... })
```

**After:**

```rust
span!("name", scope: my_scope, kind: SpanKind::Server, || { ... })
```

#### change global provider registration to opt ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

Previously, `TelemetryBuilder` registered tracer and meter providers globally by default.
This is now opt-in: call `with_global_tracer_provider()` and/or `with_global_meter_provider()`
to enable global registration.

A new `with_globals()` convenience method enables all global registrations at once (tracer
provider, meter provider, log bridge, tracing bridge, and propagator).

Migration: If you previously relied on global registration, use `with_globals()` or call the
individual methods as needed:

```rust
// Enable everything globally
Telemetry::builder(config)
    .with_globals()
    .build()

// Or opt in selectively
Telemetry::builder(config)
    .with_global_tracer_provider()
    .with_global_meter_provider()
    .build()
```

#### use global text map propagator in tower middleware ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

`http_server_propagation()` and `http_client_propagation()` on `ServiceBuilderExt` no longer accept a propagator argument. They now use the globally registered text map propagator instead.

`Telemetry::propagator()` has been removed. Use `opentelemetry::global::get_text_map_propagator` directly if you need manual context extraction or injection.

Migration: Register your propagator globally (e.g. via `TelemetryBuilder::with_global_propagator()`) and remove the propagator argument from `http_server_propagation()` and `http_client_propagation()` call sites.


### ✨ Features

#### add explicit parent context support to span! macro ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

The `span!` macro now supports an optional `parent:` parameter to specify
an explicit parent context instead of using the current context.

This is useful when you need to create spans with a specific parent, such as
when passing context across task boundaries or when the parent context was
captured earlier:

```rust
use apollo_opentelemetry::span;
use opentelemetry::Context;
use opentelemetry::trace::TraceContextExt;

let parent_span = span!("parent");
let parent_cx = Context::current_with_span(parent_span);

// Create a child span with explicit parent
span!("child", parent: &parent_cx, || {
    // This span's parent comes from parent_cx, not Context::current()
});

// Works with all forms: return, closure, async
let _span = span!("name", parent: &parent_cx);
span!("async-child", parent: &parent_cx, async { /* ... */ }).await;
```



## [0.4.0]

### ✨ Features

#### add `with_periodic_reader` to TelemetryBuilder ([#308](https://github.com/apollographql/apollo-platform-rs/pull/308)) by @BrynCooke

Enables push-based metric export by allowing users to add a `PeriodicReader` to the telemetry configuration programmatically.

For example:

```
let telemetry = Telemetry::builder(config)                                                                                                                                                                                                                                                              
    .with_periodic_reader(reader)                                                                                                                                                                                                                                                                       
    .build()                                                                                                                                                                                                                                                                                            
    .unwrap();
```


### 🐛 Bug Fixes

#### handle telemetry shutdown correctly in single-threaded tokio runtimes ([#307](https://github.com/apollographql/apollo-platform-rs/pull/307)) by @BrynCooke

Previously, calling `shutdown()` in a single-threaded tokio runtime (common in
test environments) could panic because `block_in_place` is not supported in that
context. Now the shutdown logic detects the runtime flavor and does not use `block_in_place` within a current thread runtime.



## [0.3.0]

### ✨ Features

#### add support for dynamic span names in the span macro ([#292](https://github.com/apollographql/apollo-platform-rs/pull/292)) by @BrynCooke

The `span!` macro now accepts expressions (variables, function calls, `format!`, etc.)
in addition to string literals for span names. This enables runtime-determined span names
for use cases like including request IDs or other dynamic identifiers.

When using an explicit scope, wrap expression names in parentheses to disambiguate
from attribute patterns: `span!(scope, (name_expr))`.

#### add YAML configuration support for OpenTelemetry metric views ([#291](https://github.com/apollographql/apollo-platform-rs/pull/291)) by @BrynCooke

Metric views can now be configured via YAML to customize how metrics are
aggregated and exported. Views allow you to:

- Drop unwanted metrics by name pattern (e.g., `internal.*`)
- Rename metrics and update descriptions
- Customize histogram bucket boundaries
- Filter which attributes are included in metric streams
- Set cardinality limits per metric



## [0.2.0]

### 💥 Breaking Changes

#### add explicit instrumentation scope to traced layer, service, and macros ([#285](https://github.com/apollographql/apollo-platform-rs/pull/285)) by @BrynCooke

`TracedLayer::new()`, `TracedService::new()`, and `ServiceBuilderExt::traced()`
now require a `&'static InstrumentationScope` parameter. The `span!` macro and
`#[traced]` attribute now accept an optional `InstrumentationScope` expression
as the first argument to control which tracer is used for span creation.

The `default_instrumentation_scope!` macro returns a cached `&'static InstrumentationScope`
for the calling crate (using `LazyLock`), making it efficient to use in hot paths.

##### Tower middleware migration

Add an instrumentation scope parameter to all `traced()` calls:

```rust
// Before
.traced(|req| SpanBuilder::from_name("handle"))

// After
.traced(default_instrumentation_scope!(), |req| SpanBuilder::from_name("handle"))
```

##### Macro migration

The `span!` and `#[traced]` macros now accept an `&InstrumentationScope` expression
instead of a string literal for explicit scope:

```rust
// Before (string literal tracer name - no longer supported)
span!("my-tracer", "span-name")
#[traced("my-tracer", "span-name")]

// After (InstrumentationScope expression)
span!(my_scope, "span-name")
#[traced(my_scope, "span-name")]

// Or use the default scope macro
span!(default_instrumentation_scope!(), "span-name")
#[traced(default_instrumentation_scope!(), "span-name")]
```

#### auto-set span status from Result in span! and ([#276](https://github.com/apollographql/apollo-platform-rs/pull/276)) by @BrynCooke

**Breaking change:** The `span!` macro sync block form now requires explicit closure syntax.

Before:

```rust
span!("process", { do_work() })
```

After:

```rust
span!("process", || { do_work() })
span!("process", move || { do_work() })  // move closure also supported
```

This change makes the closure explicit, so users naturally expect `?` to return from the closure rather than the parent function.

Both `span!` closure/async forms and `#[traced]` functions now automatically set span status based on the return value:

- `Result::Ok(_)` → span status set to `Ok`
- `Result::Err(e)` → span status set to `Error` with error message
- Non-`Result` types → span status unchanged

```rust
use apollo_opentelemetry::span;

fn process() -> Result<(), String> {
    span!("process", || {
        do_work()?;
        Ok(())
    })
}
```

The async block form also supports `async move`:

```rust
span!("fetch", async move {
    fetch_data().await
}).await;
```


### ✨ Features

#### add programmatic resource configuration via builder API ([#284](https://github.com/apollographql/apollo-platform-rs/pull/284)) by @BrynCooke

Adds `with_resource_builder()` to `TelemetryBuilder` for configuring
OpenTelemetry resource attributes programmatically. This allows setting
service name, version, and custom attributes directly in code rather
than only through configuration files.

Attributes from the builder are merged with config file values, with
builder values taking precedence on conflicts. This lets you override
specific attributes (like `service.name`) while keeping other
config-defined attributes.

#### add `Telemetry::none()` for no-op telemetry ([#281](https://github.com/apollographql/apollo-platform-rs/pull/281)) by @BrynCooke

Creates a telemetry instance with no providers or output, useful for tests
or when telemetry should be completely disabled without configuration parsing.

#### add HTTP context propagation middleware for tower services ([#277](https://github.com/apollographql/apollo-platform-rs/pull/277)) by @goto-bus-stop

Adds tower middleware for OpenTelemetry trace context propagation in HTTP
requests. New `http_server_propagation()` and `http_client_propagation()`
methods on `ServiceBuilderExt` allow extracting trace context from incoming
requests and injecting it into outgoing requests.

Also adds `Telemetry::propagator()` to get a configured composite propagator,

#### add tower middleware for OpenTelemetry span instrumentation ([#278](https://github.com/apollographql/apollo-platform-rs/pull/278)) by @BrynCooke

Adds a new `tower` feature that provides `Layer` and `Service` implementations
for instrumenting tower services with OpenTelemetry spans.

- `ServiceBuilderExt::traced()` - wraps services with span instrumentation. Takes
a closure that returns a `SpanBuilder`, and creates the span lazily on first
poll (ensuring spans are only started when work actually begins).
- `ServiceBuilderExt::record_result()` - sets span status based on the service's
`Result`: `Ok` sets status to Ok, `Err` sets status to Error with the message.


### 🔧 Other Changes

#### use fully qualified paths in span! macro ([#282](https://github.com/apollographql/apollo-platform-rs/pull/282)) by @BrynCooke

Removes `use` imports from macro expansion in favor of fully qualified paths,
improving hygiene and avoiding potential name conflicts in user code.



## [0.1.1]

### ✨ Features

#### Initial release

Initial release supporting configuration and export via console and otlp for logs, metrics and traces.
