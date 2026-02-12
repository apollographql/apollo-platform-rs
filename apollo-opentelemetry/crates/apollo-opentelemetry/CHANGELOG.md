# Changelog

All notable changes to **apollo-opentelemetry** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### add stdout feature for console telemetry output ([#247](https://github.com/apollographql/apollo-platform-rs/pull/247)) by @BrynCooke

Adds a new `stdout` feature flag that enables console-based telemetry exporters
for traces, metrics, and logs. When enabled, the `Console` exporter variant
becomes available in configuration, outputting telemetry data to stdout in
either JSON, pretty-printed text, or auto-detected format.

#### enable exporter feature flags by default ([#248](https://github.com/apollographql/apollo-platform-rs/pull/248)) by @goto-bus-stop

apollo-opentelemetry comes with configuration options for several APMs behind
feature flags. Since most products will want to allow their users to pick
between all available exporters, all exporter features are now enabled by
default.

#### add ([#245](https://github.com/apollographql/apollo-platform-rs/pull/245)) by @BrynCooke

Provides a declarative way to instrument functions with OpenTelemetry spans.
The macro supports both sync and async functions, custom span names, span kinds,
and attributes. Function parameters can be annotated with `#[attr]` to automatically
capture them as span attributes.

#### add rate-limited telemetry processors for spans and logs ([#236](https://github.com/apollographql/apollo-platform-rs/pull/236)) by @BrynCooke

Introduces `RateLimitedSpanProcessor` and `RateLimitedLogProcessor` that wrap
existing OpenTelemetry processors to enforce configurable rate limits. This
provides cost protection against runaway telemetry from infinite loops or
unexpected load spikes.

Rate-limited items are dropped before entering the batch queue, and the
processors log periodic warnings (default: every 60s) to avoid log spam while
still alerting operators to the issue.

#### add span_attr, span_ok and span_err macros ([#246](https://github.com/apollographql/apollo-platform-rs/pull/246)) by @BrynCooke

Adds three new public macros for manipulating the current span from within
instrumented code:

- `span_attr!("key" = value, ...)` - sets one or more attributes on the current span
- `span_err!("message", args...)` - marks the span status as error with a formatted message
- `span_ok!()` - marks the span status as ok

#### add ToValue trait for flexible span attribute conversion ([#244](https://github.com/apollographql/apollo-platform-rs/pull/244)) by @BrynCooke

Introduces the `ToValue` trait for converting types into OpenTelemetry attribute
values, with built-in support for primitives, `Option<T>`, and common HTTP/gRPC types.

Key improvements:

- Span and event attributes now support `Option<T>` - `None` values are automatically
skipped rather than causing errors
- The `?` operator can be used in attribute expressions for optional chaining
(e.g., `"user.name" = request.user?.name`)
- New feature flags `http` and `grpc` enable `ToValue` implementations for
`http::Method`, `http::StatusCode`, `tonic::Code`, `tonic::Status`, and metadata types

#### add span! and span_event! macros for telemetry instrumentation ([#239](https://github.com/apollographql/apollo-platform-rs/pull/239)) by @BrynCooke

Provides concise syntax for creating OpenTelemetry spans and adding events
to the current span.

The `span!` macro supports optional span kind and
attributes, with the tracer name defaulting to the crate name.

The `span_event!` macro adds timestamped events with optional attributes to
the currently active span.

#### add telemetry initialization from configuration ([#235](https://github.com/apollographql/apollo-platform-rs/pull/235)) by @BrynCooke

Adds the ability to initialize OpenTelemetry providers (traces, metrics, logs) from configuration. The new `Telemetry` struct provides unified management with automatic shutdown.

Supported exporters (via feature flags):

- `otlp` - OTLP HTTP and gRPC exporters
- `honeycomb` - Honeycomb with team authentication
- `new-relic` - New Relic with license key authentication
- `grafana-cloud` - Grafana Cloud with Basic auth
- `datadog-otlp` - Datadog OTLP intake endpoints

#### add OpenTelemetry configuration types crate ([#233](https://github.com/apollographql/apollo-platform-rs/pull/233)) by @BrynCooke

Adds the `apollo-opentelemetry` crate, initially providing typed configuration for
OpenTelemetry, following the OTel declarative configuration standard.

Includes configuration types for:

- Tracer, meter, and logger providers with batch/simple processors
- OTLP HTTP/gRPC exporters with full TLS and compression support
- First-class APM vendor presets: Datadog, New Relic, Honeycomb, Grafana Cloud
- Sampling strategies (always on/off, ratio-based, parent-based)
- Resource attributes, propagators, and attribute limits
- Metric views and aggregation configuration


