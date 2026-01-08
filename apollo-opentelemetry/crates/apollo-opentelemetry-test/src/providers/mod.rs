//! Runtime-aware providers that dispatch to test-specific providers.
//!
//! Each test gets its own `SdkTracerProvider` and `SdkMeterProvider` with
//! isolated span, log, and metric collection. The runtime-aware providers
//! dispatch to the correct test's provider based on thread-local storage.

mod logger;
mod meter;
mod tracer;

pub use logger::RuntimeAwareLogger;
pub use meter::RuntimeAwareMeterProvider;
pub use tracer::RuntimeAwareTracerProvider;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::Duration;

use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use opentelemetry_sdk::trace::{
    InMemorySpanExporter, SdkTracerProvider, SimpleSpanProcessor, SpanData,
};

use crate::ser::{SerializableMetric, collect_metrics_from_resource};

/// Unique identifier for a test context, derived from thread ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TestContextId(u64);

impl TestContextId {
    /// Create a new test context ID from a thread ID.
    fn from_thread(id: std::thread::ThreadId) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut hasher);
        Self(hasher.finish())
    }

    /// Get the context ID for the current thread.
    pub fn current() -> Self {
        Self::from_thread(std::thread::current().id())
    }
}

/// A captured log record.
#[derive(Debug, Clone)]
pub struct CapturedLog {
    /// The log level.
    pub level: log::Level,
    /// The log target (usually the module path).
    pub target: String,
    /// The log message.
    pub message: String,
    /// The module path where the log was emitted.
    pub module_path: Option<String>,
    /// The file where the log was emitted.
    pub file: Option<String>,
    /// The line number where the log was emitted.
    pub line: Option<u32>,
    /// Structured key-value pairs from the log record.
    pub attributes: std::collections::BTreeMap<String, String>,
}

/// Providers and telemetry collection for a single test.
pub(crate) struct TestProviders {
    pub(crate) tracer_provider: SdkTracerProvider,
    pub(crate) meter_provider: SdkMeterProvider,
    pub(crate) metric_exporter: InMemoryMetricExporter,
    pub(crate) span_exporter: InMemorySpanExporter,
    pub(crate) logs: Arc<Mutex<Vec<CapturedLog>>>,
    context_id: TestContextId,
}

impl TestProviders {
    /// Create new test providers with isolated span, log, and metric collection.
    fn new(context_id: TestContextId) -> Self {
        let logs = Arc::new(Mutex::new(Vec::new()));

        // Create tracer provider with in-memory span exporter
        let span_exporter = InMemorySpanExporter::default();
        let tracer_provider = SdkTracerProvider::builder()
            .with_span_processor(SimpleSpanProcessor::new(span_exporter.clone()))
            .build();

        // Create meter provider with in-memory metric exporter
        let metric_exporter = InMemoryMetricExporter::default();
        let reader = PeriodicReader::builder(metric_exporter.clone())
            .with_interval(Duration::from_millis(100))
            .build();
        let meter_provider = SdkMeterProvider::builder().with_reader(reader).build();

        Self {
            tracer_provider,
            meter_provider,
            metric_exporter,
            span_exporter,
            logs,
            context_id,
        }
    }

    /// Collect spans from this test's tracer provider.
    pub(crate) fn collect_spans(&self) -> Vec<SpanData> {
        let _ = self.tracer_provider.force_flush();
        self.span_exporter.get_finished_spans().unwrap_or_default()
    }

    /// Collect metrics from this test's meter provider.
    pub(crate) fn collect_metrics(&self) -> Vec<SerializableMetric> {
        let _ = self.meter_provider.force_flush();
        if let Ok(resource_metrics) = self.metric_exporter.get_finished_metrics() {
            let mut result = Vec::new();
            for rm in resource_metrics {
                collect_metrics_from_resource(&rm, &mut result);
            }
            // Sort by name for deterministic output
            result.sort_by(|a, b| a.name.cmp(&b.name));
            result
        } else {
            Vec::new()
        }
    }

    /// Shutdown the providers and remove from the global registry.
    pub(crate) fn shutdown(&self) {
        // Remove from global registry
        if let Ok(mut registry) = THREAD_REGISTRY.write() {
            registry.remove(&self.context_id);
        }

        // Clear thread-local
        CURRENT_PROVIDERS.with(|p| *p.borrow_mut() = None);

        // Clear the context-active guard
        CONTEXT_ACTIVE.set(false);
    }
}

/// Global registry of test providers indexed by thread ID.
pub(crate) static THREAD_REGISTRY: LazyLock<RwLock<HashMap<TestContextId, Arc<TestProviders>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

thread_local! {
    /// Thread-local reference to the current test's providers.
    pub(crate) static CURRENT_PROVIDERS: RefCell<Option<Arc<TestProviders>>> = const { RefCell::new(None) };
    /// Guard to detect nested context creation on the same thread.
    static CONTEXT_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Get the test providers for the current thread, if any.
pub(crate) fn get_test_providers() -> Option<Arc<TestProviders>> {
    CURRENT_PROVIDERS.with(|p| p.borrow().clone())
}

/// Create and register test providers for the current thread.
///
/// Returns the providers wrapped in Arc for the caller to hold.
///
/// # Panics
///
/// Panics if a `TelemetryContext` is already active on this thread.
pub(crate) fn create_test_providers() -> Arc<TestProviders> {
    if CONTEXT_ACTIVE.get() {
        panic!(
            "TelemetryContext already active on this thread. \
             Only one TelemetryContext can be active per thread at a time. \
             Drop the existing context before creating a new one."
        );
    }
    CONTEXT_ACTIVE.set(true);

    let id = TestContextId::current();
    let providers = Arc::new(TestProviders::new(id));

    // Register in global registry
    if let Ok(mut registry) = THREAD_REGISTRY.write() {
        registry.insert(id, Arc::clone(&providers));
    }

    // Set thread-local for fast access
    CURRENT_PROVIDERS.with(|p| *p.borrow_mut() = Some(Arc::clone(&providers)));

    providers
}
