//! Automatic installation of test telemetry providers.
//!
//! This module uses `ctor` to automatically install runtime-aware providers
//! when the test crate is loaded.

use opentelemetry_appender_log::OpenTelemetryLogBridge;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::providers::{
    TestScopedLoggerProvider, TestScopedMeterProvider, TestScopedTracerProvider,
};

/// Install the runtime-aware telemetry providers globally.
///
/// This is called automatically via `ctor` when the crate is loaded.
/// It sets up:
/// - The W3C trace context propagator as the global text map propagator
/// - A global tracer provider that dispatches to test contexts
/// - A global meter provider that dispatches to test contexts
/// - A global `log` bridge that dispatches to test contexts
/// - A global `tracing` bridge that dispatches to test contexts
///
/// Both bridges route through [`TestScopedLoggerProvider`], so logs from both
/// `log::` and `tracing::` macros are captured by whichever [`TelemetryContext`]
/// is active on the current thread.
///
/// # Safety
///
/// This runs before `main`, when the Rust runtime may not be fully set up.
/// That is sound here because it only allocates, reads environment variables
/// and stores values in the `opentelemetry`, `log` and `tracing` globals. It
/// does not spawn threads, perform I/O or depend on other constructors.
#[ctor::ctor(unsafe)]
fn install_test_telemetry() {
    // Install W3C trace context propagator globally so tower propagation middleware works
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );

    // Install runtime-aware tracer provider
    let tracer_provider = TestScopedTracerProvider::new();
    opentelemetry::global::set_tracer_provider(tracer_provider);

    // Install runtime-aware meter provider
    let meter_provider = TestScopedMeterProvider::new();
    opentelemetry::global::set_meter_provider(meter_provider);

    // Install runtime-aware logger provider via OpenTelemetry log bridge.
    // This bridges the `log` crate to OTel's logging subsystem.
    let logger_provider = TestScopedLoggerProvider::new();
    let otel_log_bridge = OpenTelemetryLogBridge::new(&logger_provider);

    // Apply RUST_LOG filtering.
    // Default to "trace" if RUST_LOG is not set (capture everything in tests).
    let mut builder = env_filter::Builder::new();
    builder.filter_level(log::LevelFilter::Trace);
    // Filter out OTel internal logs to prevent infinite recursion.
    // OTel SDK emits tracing logs internally (via `internal-logs` feature),
    // which get bridged to `log`, then to our OTel bridge, causing a cycle.
    builder.filter_module("opentelemetry", log::LevelFilter::Off);
    builder.filter_module("opentelemetry_sdk", log::LevelFilter::Off);
    if let Ok(rust_log) = std::env::var("RUST_LOG") {
        builder.parse(&rust_log);
    }
    let filter = builder.build();
    let max_level = filter.filter();
    let logger = env_filter::FilteredLog::new(otel_log_bridge, filter);
    log::set_logger(Box::leak(Box::new(logger)))
        .expect("failed to install test logger - another logger is already set");
    log::set_max_level(max_level);

    // Install runtime-aware logger provider via OpenTelemetry tracing bridge.
    // This bridges the `tracing` crate to OTel's logging subsystem.
    let tracing_logger_provider = TestScopedLoggerProvider::new();
    let otel_tracing_bridge =
        opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge::new(
            &tracing_logger_provider,
        );
    let tracing_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("trace"))
        .add_directive("opentelemetry=off".parse().unwrap())
        .add_directive("opentelemetry_sdk=off".parse().unwrap());
    tracing_subscriber::registry()
        .with(tracing_filter)
        .with(otel_tracing_bridge)
        .try_init()
        .expect("failed to install test tracing subscriber - another subscriber is already set");
}
