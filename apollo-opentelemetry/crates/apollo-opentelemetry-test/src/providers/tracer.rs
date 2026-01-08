//! Runtime-aware tracer provider for test isolation.

use std::borrow::Cow;

use opentelemetry::InstrumentationScope;
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;

use super::get_test_providers;

/// A tracer provider that dispatches to test-specific providers based on context.
///
/// When a test context is active (registered via `TestContext`), tracers are
/// obtained from that test's isolated `SdkTracerProvider`. Otherwise, tracers
/// come from a fallback provider (spans will be discarded).
#[derive(Debug)]
pub struct RuntimeAwareTracerProvider {
    fallback: SdkTracerProvider,
}

impl Default for RuntimeAwareTracerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeAwareTracerProvider {
    /// Create a new runtime-aware tracer provider.
    pub fn new() -> Self {
        // Fallback provider with no processors - spans are discarded
        let fallback = SdkTracerProvider::builder().build();
        Self { fallback }
    }
}

impl TracerProvider for RuntimeAwareTracerProvider {
    type Tracer = <SdkTracerProvider as TracerProvider>::Tracer;

    fn tracer(&self, name: impl Into<Cow<'static, str>>) -> Self::Tracer {
        if let Some(providers) = get_test_providers() {
            providers.tracer_provider.tracer(name)
        } else {
            self.fallback.tracer(name)
        }
    }

    fn tracer_with_scope(&self, scope: InstrumentationScope) -> Self::Tracer {
        if let Some(providers) = get_test_providers() {
            providers.tracer_provider.tracer_with_scope(scope)
        } else {
            self.fallback.tracer_with_scope(scope)
        }
    }
}
