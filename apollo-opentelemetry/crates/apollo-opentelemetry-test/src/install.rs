//! Automatic installation of test telemetry providers.
//!
//! This module uses `ctor` to automatically install runtime-aware providers
//! when the test crate is loaded.

use crate::providers::{RuntimeAwareLogger, RuntimeAwareMeterProvider, RuntimeAwareTracerProvider};

/// Install the runtime-aware telemetry providers globally.
///
/// This is called automatically via `ctor` when the crate is loaded.
/// It sets up:
/// - A global tracer provider that dispatches to test contexts
/// - A global meter provider that dispatches to test contexts
/// - A global logger that dispatches to test contexts
#[ctor::ctor]
fn install_test_telemetry() {
    // Install runtime-aware tracer provider
    let tracer_provider = RuntimeAwareTracerProvider::new();
    opentelemetry::global::set_tracer_provider(tracer_provider);

    // Install runtime-aware meter provider
    let meter_provider = RuntimeAwareMeterProvider::new();
    opentelemetry::global::set_meter_provider(meter_provider);

    // Install runtime-aware logger
    // Note: This will fail silently if another logger is already set,
    // which is fine - it means the test framework has its own logging
    let logger = RuntimeAwareLogger;
    let _ = log::set_logger(Box::leak(Box::new(logger)));
    log::set_max_level(log::LevelFilter::Trace);
}
