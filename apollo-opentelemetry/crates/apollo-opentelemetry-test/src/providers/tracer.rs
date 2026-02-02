//! Runtime-aware tracer provider for test isolation.

use std::borrow::Cow;
use std::time::Duration;

use opentelemetry::InstrumentationScope;
use opentelemetry::trace::TracerProvider;
use opentelemetry_sdk::trace::{SdkTracerProvider, SpanData, SpanExporter, SpanProcessor};

use super::get_test_providers;
use super::print::{SharedWriter, print_span};

/// A span processor that prints spans to a writer and exports them.
pub(crate) struct PrintingSpanProcessor<E: SpanExporter> {
    exporter: E,
    writer: SharedWriter,
    use_color: bool,
}

impl<E: SpanExporter> PrintingSpanProcessor<E> {
    pub fn new(exporter: E, writer: SharedWriter, use_color: bool) -> Self {
        Self {
            exporter,
            writer,
            use_color,
        }
    }
}

impl<E: SpanExporter> std::fmt::Debug for PrintingSpanProcessor<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrintingSpanProcessor").finish()
    }
}

impl<E: SpanExporter + 'static> SpanProcessor for PrintingSpanProcessor<E> {
    fn on_start(&self, _span: &mut opentelemetry_sdk::trace::Span, _cx: &opentelemetry::Context) {}

    fn on_end(&self, span: SpanData) {
        print_span(&self.writer, &span, self.use_color);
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
pub(crate) struct TestScopedTracerProvider {
    fallback: SdkTracerProvider,
}

impl Default for TestScopedTracerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TestScopedTracerProvider {
    /// Create a new runtime-aware tracer provider.
    pub fn new() -> Self {
        // Fallback provider with no processors - spans are discarded
        let fallback = SdkTracerProvider::builder().build();
        Self { fallback }
    }
}

impl TracerProvider for TestScopedTracerProvider {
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
