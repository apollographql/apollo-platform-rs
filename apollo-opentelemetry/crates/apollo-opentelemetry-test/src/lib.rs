//! Test utilities for OpenTelemetry with automatic telemetry isolation.
//!
//! This crate provides utilities for testing OpenTelemetry instrumentation,
//! including snapshot-based span, metric, and log assertions.
//!
//! # Quick Start
//!
//! Add this crate as a dev dependency. It automatically configures the
//! following globals at startup:
//!
//! - **Text map propagator**: W3C trace context only (`traceparent`/`tracestate`)
//! - **Tracer provider**: dispatches to the current test context
//! - **Meter provider**: dispatches to the current test context
//! - **Logger**: dispatches to the current test context
//!
//! # Asserting Spans
//!
//! ```
//! use apollo_opentelemetry_test::{TelemetryContext, assert_span};
//! use opentelemetry::trace::{SpanKind, Tracer, TracerProvider};
//!
//! let ctx = TelemetryContext::new();
//!
//! // Create a span
//! let provider = opentelemetry::global::tracer_provider();
//! let tracer = provider.tracer("example");
//! tracer.in_span("my-operation", |_| {});
//!
//! // Assert the span exists
//! assert_span!(ctx, "my-operation");
//!
//! // Assert with span kind
//! assert_span!(ctx, "my-operation", kind = SpanKind::Internal);
//! ```
//!
//! # Asserting Logs
//!
//! ```
//! use apollo_opentelemetry_test::{TelemetryContext, assert_log};
//! use log::info;
//!
//! let ctx = TelemetryContext::new();
//!
//! info!("hello world");
//!
//! assert_log!(ctx, "hello world");
//! assert_log!(ctx, "hello world", level = log::Level::Info);
//! ```
//!
//! # Asserting Metrics
//!
//! ```
//! use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
//! use opentelemetry::metrics::MeterProvider;
//!
//! let ctx = TelemetryContext::new();
//!
//! // Record a metric
//! let provider = opentelemetry::global::meter_provider();
//! let meter = provider.meter("example");
//! let counter = meter.u64_counter("requests").build();
//! counter.add(1, &[]);
//!
//! assert_metric!(ctx, "requests");
//! ```
//!
//! # Snapshot Testing
//!
//! Use snapshot macros to capture all telemetry for review:
//!
//! - [`assert_spans_snapshot!`]
//! - [`assert_logs_snapshot!`]
//! - [`assert_metrics_snapshot!`]
//!
//! These macros support both file and inline snapshots (use `@"..."` for inline).
//!
//! # Metric Views
//!
//! Use [`TelemetryContext::builder()`] to configure metric views for testing
//! view transformations:
//!
//! ```
//! use apollo_opentelemetry_test::TelemetryContext;
//! use opentelemetry::metrics::MeterProvider;
//! use opentelemetry_sdk::metrics::{Instrument, Stream, StreamBuilder};
//!
//! // Create a view that renames metrics starting with "internal."
//! let ctx = TelemetryContext::builder()
//!     .with_view(|instrument: &Instrument| {
//!         if instrument.name().starts_with("internal.") {
//!             let new_name = instrument.name().replace("internal.", "app.");
//!             Some(StreamBuilder::default().with_name(new_name).build().unwrap())
//!         } else {
//!             None
//!         }
//!     })
//!     .build();
//!
//! let provider = opentelemetry::global::meter_provider();
//! let meter = provider.meter("test");
//! let counter = meter.u64_counter("internal.requests").build();
//! counter.add(1, &[]);
//!
//! // The metric is renamed by the view
//! let metrics = ctx.metrics();
//! assert!(metrics.iter()
//!     .flat_map(|rm| rm.scope_metrics())
//!     .flat_map(|sm| sm.metrics())
//!     .any(|m| m.name() == "app.requests"));
//! ```
//!
//! # Debugging with stdout
//!
//! Enable real-time output to see telemetry as it's captured. Run tests with
//! `cargo test -- --nocapture` to see the output.
//!
//! ```
//! use apollo_opentelemetry_test::TelemetryContext;
//! use log::info;
//!
//! let ctx = TelemetryContext::builder().with_stdout().build();
//!
//! info!(target: "my_app", "starting up");
//! // Prints: 12:34:56.789 [INFO] my_app, starting up
//! ```
//!
//! # Test Isolation
//!
//! Each [`TelemetryContext`] captures telemetry only from its thread. Tests
//! running concurrently on different threads are fully isolated from each other.
//!
//! ## Async Tests and Tokio Tasks
//!
//! In async tests, telemetry context is automatically shared with tasks spawned
//! via [`tokio::spawn`].
//!
//! ```
//! use apollo_opentelemetry_test::{TelemetryContext, assert_span};
//! use opentelemetry::trace::{Tracer, TracerProvider};
//!
//! let rt = tokio::runtime::Runtime::new().unwrap();
//! rt.block_on(async {
//!     let ctx = TelemetryContext::new();
//!
//!     tokio::spawn(async {
//!         let provider = opentelemetry::global::tracer_provider();
//!         let tracer = provider.tracer("test");
//!         tracer.in_span("spawned-span", |_| {});
//!     }).await.unwrap();
//!
//!     // Telemetry from spawned task is captured
//!     assert_span!(ctx, "spawned-span");
//! });
//! ```
//!
//! ## Regular Threads
//!
//! Telemetry context does **not** propagate to threads spawned via
//! [`std::thread::spawn`]. Each thread must create its own `TelemetryContext`.
//! Support will be added once [thread_spawn_hooks](https://github.com/rust-lang/rust/issues/132951) are stabilized.
//!
//! ```
//! use apollo_opentelemetry_test::TelemetryContext;
//! use std::thread;
//!
//! let ctx = TelemetryContext::new();
//!
//! // This will NOT capture telemetry from the parent context!
//! // The spawned thread needs its own TelemetryContext.
//! thread::spawn(|| {
//!     // ... telemetry here is not captured
//!     // Factor out your code and unit test that separately.
//! }).join().unwrap();
//! ```

mod context;
mod install;
mod macros;
mod processors;
mod providers;
mod ser;

pub use context::{OutputBuffer, TelemetryContext, TelemetryContextBuilder};

/// Re-export insta for use in snapshot macros.
pub use insta;

/// Re-export stdext for use in snapshot macros.
pub use stdext;

/// Internal module for macro implementation. Not part of the public API.
#[doc(hidden)]
pub mod private {
    pub use crate::macros::{
        AttributeMatcher, ExpectedAttr, MatchMetricValue, MessageMatch, assert_log_with_attrs,
        assert_metric, assert_span_with_attrs, level_to_severity,
    };
    pub use crate::ser::{Log, Span};

    pub fn snapshot_metrics(ctx: &crate::TelemetryContext) -> Vec<crate::ser::metrics::Metric> {
        ctx.snapshot_metrics()
    }

    pub use opentelemetry_sdk::trace::SpanData;
}
