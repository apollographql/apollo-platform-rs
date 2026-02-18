# Changelog

All notable changes to **apollo-opentelemetry** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0]

### 💥 Breaking Changes

#### replace `crate_name!` macro with `default_instrumentation_scope!` ([#286](https://github.com/apollographql/apollo-platform-rs/pull/286)) by @BrynCooke

The `crate_name!` macro has been replaced with `default_instrumentation_scope!`,
which returns a `&'static InstrumentationScope` containing both the crate name
and version. This provides richer telemetry metadata and aligns with OpenTelemetry
best practices for instrumentation scoping.

The `span!` macro, `#[traced]` attribute, `TracedLayer`, and `TracedService` now
accept an `&InstrumentationScope` instead of a tracer name string.

Migration:

```rust
// Before
use apollo_opentelemetry::crate_name;
let tracer = opentelemetry::global::tracer(crate_name!());
.traced(crate_name!(), |req| SpanBuilder::from_name("handle"))
#[traced("my-tracer", "span-name")]

// After
use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::trace::TracerProvider;
let tracer = opentelemetry::global::tracer_provider()
    .tracer_with_scope(default_instrumentation_scope!().clone());
.traced(default_instrumentation_scope!(), |req| SpanBuilder::from_name("handle"))
#[traced(default_instrumentation_scope!(), "span-name")]
```

#### add explicit instrumentation scope to traced layer, service, and macros ([#285](https://github.com/apollographql/apollo-platform-rs/pull/285)) by @BrynCooke

`TracedLayer::new()`, `TracedService::new()`, and `ServiceBuilderExt::traced()`
now require a `&'static InstrumentationScope` parameter. The `span!` macro and
`#[traced]` attribute now accept an optional `InstrumentationScope` expression
as the first argument to control which tracer is used for span creation.

The `default_instrumentation_scope!` macro returns a cached `&'static InstrumentationScope`
for the calling crate (using `LazyLock`), making it efficient to use in hot paths.

### Tower middleware migration

Add an instrumentation scope parameter to all `traced()` calls:

```rust
// Before
.traced(|req| SpanBuilder::from_name("handle"))

// After
.traced(default_instrumentation_scope!(), |req| SpanBuilder::from_name("handle"))
```

### Macro migration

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
