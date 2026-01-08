//! Runtime-aware meter provider for test isolation.

use opentelemetry::InstrumentationScope;
use opentelemetry::metrics::{Meter, MeterProvider};
use opentelemetry_sdk::metrics::SdkMeterProvider;

use super::get_test_providers;

/// A meter provider that dispatches to test-specific collectors based on context.
///
/// When a test context is active (registered via `TelemetryContext`), meters are
/// obtained from that test's isolated `SdkMeterProvider`. Otherwise, meters
/// come from a fallback provider (metrics will be discarded).
#[derive(Debug)]
pub(crate) struct RuntimeAwareMeterProvider {
    fallback: SdkMeterProvider,
}

impl Default for RuntimeAwareMeterProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeAwareMeterProvider {
    /// Create a new runtime-aware meter provider.
    pub fn new() -> Self {
        // Fallback provider with no readers - metrics are discarded
        let fallback = SdkMeterProvider::builder().build();
        Self { fallback }
    }
}

impl MeterProvider for RuntimeAwareMeterProvider {
    fn meter(&self, name: &'static str) -> Meter {
        if let Some(providers) = get_test_providers() {
            providers.meter_provider.meter(name)
        } else {
            self.fallback.meter(name)
        }
    }

    fn meter_with_scope(&self, scope: InstrumentationScope) -> Meter {
        if let Some(providers) = get_test_providers() {
            providers.meter_provider.meter_with_scope(scope)
        } else {
            self.fallback.meter_with_scope(scope)
        }
    }
}
