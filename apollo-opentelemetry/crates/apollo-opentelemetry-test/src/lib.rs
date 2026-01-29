//! Test utilities for OpenTelemetry with automatic telemetry isolation.
//!
//! This crate provides utilities for testing OpenTelemetry instrumentation,
//! including snapshot-based span, metric, and log assertions.
//!
//! # Quick Start
//!
//! Add this crate as a dev dependency. It automatically configures global
//! OpenTelemetry providers and the `log` logger at startup.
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
//! - [`assert_spans_snapshot!`] / [`assert_spans_snapshot_inline!`]
//! - [`assert_logs_snapshot!`] / [`assert_logs_snapshot_inline!`]
//! - [`assert_metrics_snapshot!`] / [`assert_metrics_snapshot_inline!`]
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
//! let ctx = TelemetryContext::with_stdout();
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
//! Support will be added once (thread_spawn_hooks](https://github.com/rust-lang/rust/issues/132951) are stabilized.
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
//!     let thread_ctx = TelemetryContext::new();
//!     // ... telemetry here goes to thread_ctx, not ctx
//! }).join().unwrap();
//! ```

mod context;
mod install;
mod macros;
mod providers;
mod ser;

pub use context::TelemetryContext;

/// Re-export insta for use in snapshot macros.
pub use insta;

/// Internal module for macro implementation. Not part of the public API.
#[doc(hidden)]
pub mod private {
    pub use crate::macros::{
        DynAttributeMatcher, DynMetricAttributeMatcher, DynSpanAttributeMatcher, ExpectedAttr,
        ExpectedMetricAttr, ExpectedSpanAttr, assert_log_with_attrs, assert_metric_with_attrs,
        assert_span_with_attrs, extract_test_name, find_log, format_attr_not_found,
        format_type_mismatch, level_to_severity, log_attrs_match,
    };
    pub use crate::ser::metrics::{Metric, MetricData};
    pub use crate::ser::{
        AttributeMatcher, Event, Link, Log, ResourceMetrics, Span, describe_any_value,
        describe_value, expect_string_body,
    };
}
