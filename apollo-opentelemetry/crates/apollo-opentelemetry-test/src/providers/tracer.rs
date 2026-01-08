//! Runtime-aware tracer provider for test isolation.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use opentelemetry::InstrumentationScope;
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::{SdkTracerProvider, SpanData, SpanExporter, SpanProcessor};

use super::get_test_providers;
use super::print::print_span;

/// A span processor that prints spans to stdout when they end.
#[derive(Debug)]
pub(crate) struct PrintingSpanProcessor<E: SpanExporter> {
    exporter: E,
    print_enabled: Arc<AtomicBool>,
}

impl<E: SpanExporter> PrintingSpanProcessor<E> {
    pub fn new(exporter: E, print_enabled: Arc<AtomicBool>) -> Self {
        Self {
            exporter,
            print_enabled,
        }
    }
}

impl<E: SpanExporter + 'static> SpanProcessor for PrintingSpanProcessor<E> {
    fn on_start(&self, _span: &mut opentelemetry_sdk::trace::Span, _cx: &opentelemetry::Context) {
        // Nothing to do on start
    }

    fn on_end(&self, span: SpanData) {
        if self.print_enabled.load(Ordering::Relaxed) {
            print_span(&span);
        }
        // Export the span
        let _ = futures::executor::block_on(self.exporter.export(vec![span]));
    }

    fn force_flush(&self) -> opentelemetry_sdk::error::OTelSdkResult {
        Ok(())
    }

    fn shutdown(&self) -> opentelemetry_sdk::error::OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> opentelemetry_sdk::error::OTelSdkResult {
        Ok(())
    }
}

/// A tracer provider that dispatches to test-specific providers based on context.
///
/// When a test context is active (registered via `TestContext`), tracers are
/// obtained from that test's isolated `SdkTracerProvider`. Otherwise, tracers
/// come from a fallback provider (spans will be discarded).
#[derive(Debug)]
pub(crate) struct RuntimeAwareTracerProvider {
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
