//! Runtime-aware providers that dispatch to test-specific providers.
//!
//! Each test gets its own `SdkTracerProvider` and `SdkMeterProvider` with
//! isolated span, log, and metric collection. The runtime-aware providers
//! dispatch to the correct test's provider based on the tokio runtime ID
//! (for async tests) or thread ID (for sync tests).
//!
//! This design allows `tokio::spawn`ed tasks to share telemetry context with
//! their parent test, since all tasks in the same runtime share the same ID.

mod logger;
mod meter;
mod tracer;

pub(crate) use logger::TestScopedLoggerProvider;
pub(crate) use meter::TestScopedMeterProvider;
pub(crate) use tracer::TestScopedTracerProvider;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock, RwLock, Weak};
use std::time::Duration;

use apollo_opentelemetry_stdout::__private::{
    OutputFormat, SharedWriter, StdoutLogExporter, StdoutSpanExporter,
};
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::in_memory_exporter::LogDataWithResource;
use opentelemetry_sdk::logs::{InMemoryLogExporter, SdkLoggerProvider};

use crate::processors::SyncLogProcessor;
use opentelemetry_sdk::metrics::data::ResourceMetrics;
use opentelemetry_sdk::metrics::reader::MetricReader;
use opentelemetry_sdk::metrics::{
    Instrument, InstrumentKind, ManualReader, Pipeline, SdkMeterProvider, Stream, Temporality,
};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};

/// A cloneable wrapper around [`ManualReader`] that can be shared between the
/// [`SdkMeterProvider`] (which takes ownership) and [`TestProviders`] (which needs to call
/// [`collect`](ManualReader::collect) to retrieve metrics).
#[derive(Clone)]
struct SharedManualReader(Arc<ManualReader>);

impl SharedManualReader {
    fn new() -> Self {
        Self(Arc::new(ManualReader::builder().build()))
    }

    fn collect(&self) -> ResourceMetrics {
        let mut rm = ResourceMetrics::default();
        let _ = self.0.collect(&mut rm);
        rm
    }
}

impl fmt::Debug for SharedManualReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SharedManualReader")
    }
}

impl MetricReader for SharedManualReader {
    fn register_pipeline(&self, pipeline: Weak<Pipeline>) {
        self.0.register_pipeline(pipeline);
    }

    fn collect(&self, rm: &mut ResourceMetrics) -> OTelSdkResult {
        self.0.collect(rm)
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn temporality(&self, kind: InstrumentKind) -> Temporality {
        self.0.temporality(kind)
    }
}

/// A boxed view function that can be stored and applied to a meter provider.
pub(crate) type BoxedView = Box<dyn Fn(&Instrument) -> Option<Stream> + Send + Sync + 'static>;

/// Options for creating test providers.
#[derive(Default)]
pub(crate) struct TestProviderOptions {
    /// Output writer for telemetry. If None, telemetry is not printed.
    pub output: Option<SharedWriter>,
    /// Whether to use ANSI color codes in output.
    pub use_color: bool,
    /// Metric views to apply.
    pub views: Vec<BoxedView>,
}

/// Providers and telemetry collection for a single test.
pub(crate) struct TestProviders {
    pub(crate) tracer_provider: SdkTracerProvider,
    pub(crate) meter_provider: SdkMeterProvider,
    pub(crate) logger_provider: SdkLoggerProvider,
    metric_reader: SharedManualReader,
    pub(crate) span_exporter: InMemorySpanExporter,
    pub(crate) log_exporter: InMemoryLogExporter,
    /// Runtime ID for async tests, used for cleanup.
    runtime_id: Option<tokio::runtime::Id>,
}

impl TestProviders {
    /// Create new test providers with isolated span, log, and metric collection.
    fn new(runtime_id: Option<tokio::runtime::Id>, options: TestProviderOptions) -> Self {
        // Create tracer provider with in-memory span exporter
        let span_exporter = InMemorySpanExporter::default();
        let tracer_provider = match options.output.clone() {
            Some(writer) => {
                let stdout_exporter = StdoutSpanExporter::with_writer(
                    OutputFormat::Pretty,
                    writer,
                    options.use_color,
                );
                SdkTracerProvider::builder()
                    .with_simple_exporter(stdout_exporter)
                    .with_simple_exporter(span_exporter.clone())
                    .build()
            }
            None => SdkTracerProvider::builder()
                .with_simple_exporter(span_exporter.clone())
                .build(),
        };

        // ManualReader is used instead of PeriodicReader to avoid a race condition where the
        // PeriodicReader background thread could fire between reset() and force_flush() in
        // collect_metrics(), causing duplicate metric exports.
        let metric_reader = SharedManualReader::new();
        let mut meter_builder = SdkMeterProvider::builder().with_reader(metric_reader.clone());
        for view in options.views {
            meter_builder = meter_builder.with_view(view);
        }
        let meter_provider = meter_builder.build();

        // Create logger provider with in-memory log exporter and optional printing.
        // We use SyncLogProcessor instead of SimpleLogProcessor to avoid the nested
        // executor issue. SimpleLogProcessor uses futures_executor::block_on() which
        // panics when called from within another executor (e.g., wiremock's Drop).
        let log_exporter = InMemoryLogExporter::default();
        let logger_provider = match options.output {
            Some(writer) => {
                let stdout_exporter =
                    StdoutLogExporter::with_writer(OutputFormat::Pretty, writer, options.use_color);
                SdkLoggerProvider::builder()
                    .with_log_processor(SyncLogProcessor::new(stdout_exporter))
                    .with_log_processor(SyncLogProcessor::new(log_exporter.clone()))
                    .build()
            }
            None => SdkLoggerProvider::builder()
                .with_log_processor(SyncLogProcessor::new(log_exporter.clone()))
                .build(),
        };

        Self {
            tracer_provider,
            meter_provider,
            logger_provider,
            metric_reader,
            span_exporter,
            log_exporter,
            runtime_id,
        }
    }

    /// Collect spans from this test's tracer provider.
    pub(crate) fn collect_spans(&self) -> Vec<SpanData> {
        let _ = self.tracer_provider.force_flush();
        self.span_exporter.get_finished_spans().unwrap_or_default()
    }

    /// Collect logs from this test's logger provider.
    pub(crate) fn collect_logs(&self) -> Vec<LogDataWithResource> {
        let _ = self.logger_provider.force_flush();
        self.log_exporter.get_emitted_logs().unwrap_or_default()
    }

    /// Collect metrics from this test's meter provider.
    pub(crate) fn collect_metrics(&self) -> Vec<ResourceMetrics> {
        vec![self.metric_reader.collect()]
    }

    /// Shutdown the providers and remove from the global registry.
    pub(crate) fn shutdown(&self) {
        // Shut down providers to release resources
        let _ = self.tracer_provider.shutdown();
        let _ = self.meter_provider.shutdown();
        let _ = self.logger_provider.shutdown();

        // Remove from global registry (async tests only)
        if let Some(id) = self.runtime_id {
            RUNTIME_REGISTRY
                .write()
                .expect("registry lock poisoned")
                .remove(&id);
        }

        // Clear thread-local cache
        CURRENT_PROVIDERS.with(|p| *p.borrow_mut() = None);

        // Clear the context-active guard
        CONTEXT_ACTIVE.set(false);
    }
}

/// Global registry of test providers indexed by tokio runtime ID.
/// Only used for async tests; sync tests use thread-local only.
pub(crate) static RUNTIME_REGISTRY: LazyLock<
    RwLock<HashMap<tokio::runtime::Id, Arc<TestProviders>>>,
> = LazyLock::new(|| RwLock::new(HashMap::new()));

thread_local! {
    /// Thread-local cache for fast provider lookup on the creating thread.
    /// Spawned tasks fall back to the global registry lookup.
    pub(crate) static CURRENT_PROVIDERS: RefCell<Option<Arc<TestProviders>>> = const { RefCell::new(None) };
    /// Guard to detect nested context creation on the same thread.
    static CONTEXT_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Get the test providers for the current execution context, if any.
///
/// First checks thread-local cache, then falls back to the global registry
/// lookup by runtime ID. This allows spawned tasks to access the same
/// providers as their parent test.
pub(crate) fn get_test_providers() -> Option<Arc<TestProviders>> {
    // Fast path: check thread-local cache (works for both sync and async on creating thread)
    let cached = CURRENT_PROVIDERS.with(|p| p.borrow().clone());
    if cached.is_some() {
        return cached;
    }

    // Slow path: look up in global registry by tokio runtime ID (spawned tasks)
    let handle = tokio::runtime::Handle::try_current().ok()?;
    RUNTIME_REGISTRY
        .read()
        .expect("registry lock poisoned")
        .get(&handle.id())
        .cloned()
}

/// Create and register test providers for the current thread.
///
/// Returns the providers wrapped in Arc for the caller to hold.
///
/// # Panics
///
/// Panics if a `TelemetryContext` is already active on this thread.
pub(crate) fn create_test_providers(options: TestProviderOptions) -> Arc<TestProviders> {
    if CONTEXT_ACTIVE.get() {
        panic!(
            "TelemetryContext already active on this thread. \
             Only one TelemetryContext can be active per thread at a time. \
             Drop the existing context before creating a new one."
        );
    }
    CONTEXT_ACTIVE.set(true);

    // Check if we're in a tokio runtime (async test)
    let runtime_id = tokio::runtime::Handle::try_current().ok().map(|h| h.id());
    let providers = Arc::new(TestProviders::new(runtime_id, options));

    // Register in global registry for async tests (allows spawned tasks to find providers)
    if let Some(id) = runtime_id {
        RUNTIME_REGISTRY
            .write()
            .expect("registry lock poisoned")
            .insert(id, Arc::clone(&providers));
    }

    // Set thread-local cache for fast access on this thread
    CURRENT_PROVIDERS.with(|p| *p.borrow_mut() = Some(Arc::clone(&providers)));

    providers
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry_sdk::metrics::reader::MetricReader;

    #[test]
    fn shared_manual_reader_metric_reader_impl() {
        // Exercise the MetricReader trait impl so all delegation methods are covered.
        // These methods are called by the SDK internally but not through our type's vtable
        // in normal usage, so they wouldn't otherwise appear in coverage.
        let reader = SharedManualReader::new();
        let _provider = SdkMeterProvider::builder()
            .with_reader(reader.clone())
            .build();

        let mut rm = ResourceMetrics::default();
        assert!(MetricReader::collect(&reader, &mut rm).is_ok());
        assert!(MetricReader::force_flush(&reader).is_ok());
        assert!(MetricReader::shutdown_with_timeout(&reader, Duration::from_secs(1)).is_ok());
    }
}
