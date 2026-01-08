//! Snapshot-based test tracer provider.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry::trace::{Tracer, TracerProvider};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{SdkTracerProvider, Span, SpanData, SpanProcessor};

use crate::ser::SerializableSpan;

/// Callback type for snapshot assertion.
pub type SnapshotCallback = Box<dyn FnOnce(Vec<SerializableSpan>) + Send>;

/// A span processor that captures spans and calls a callback on drop.
///
/// This processor collects all spans that pass through it and invokes
/// the provided callback with the collected spans when dropped.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::assert_trace_snapshot;
///
/// #[test]
/// fn test_tracing() {
///     let processor = assert_trace_snapshot!();
///     // ... configure tracer provider with processor
///     // ... run code that creates spans
///     // Snapshot assertion happens automatically on drop
/// }
/// ```
pub struct SnapshotSpanProcessor {
    spans: Mutex<Vec<SerializableSpan>>,
    callback: Mutex<Option<SnapshotCallback>>,
}

impl std::fmt::Debug for SnapshotSpanProcessor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotSpanProcessor")
            .field("spans", &self.spans.lock().unwrap().len())
            .finish()
    }
}

impl SnapshotSpanProcessor {
    /// Creates a new snapshot span processor with the given callback.
    ///
    /// The callback is invoked with the collected spans when the processor is dropped.
    pub fn new(callback: SnapshotCallback) -> Self {
        Self {
            spans: Mutex::new(Vec::new()),
            callback: Mutex::new(Some(callback)),
        }
    }

    /// Returns the collected spans.
    pub fn spans(&self) -> Vec<SerializableSpan> {
        self.spans.lock().unwrap().clone()
    }
}

impl SpanProcessor for SnapshotSpanProcessor {
    fn on_start(&self, _span: &mut Span, _cx: &Context) {}

    fn on_end(&self, span: SpanData) {
        let serializable = SerializableSpan::from(span);
        self.spans.lock().unwrap().push(serializable);
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        Ok(())
    }

    fn set_resource(&mut self, _resource: &Resource) {}
}

impl Drop for SnapshotSpanProcessor {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.lock().unwrap().take() {
            let spans = std::mem::take(&mut *self.spans.lock().unwrap());
            callback(spans);
        }
    }
}

/// Wrapper to allow `Arc<SnapshotSpanProcessor>` to implement `SpanProcessor`.
#[derive(Debug)]
struct ArcSpanProcessor(Arc<SnapshotSpanProcessor>);

impl SpanProcessor for ArcSpanProcessor {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.0.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        self.0.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        // Can't mutate through Arc, but this is acceptable for testing
        let _ = resource;
    }
}

/// A test tracer provider that wraps an SDK tracer provider with snapshot assertion on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_tracer_provider;
///
/// #[test]
/// fn test_spans() {
///     let provider = test_tracer_provider!();
///     let tracer = provider.tracer("my-service");
///     // ... create spans
///     // Snapshot asserted on drop
/// }
/// ```
pub struct TestTracerProvider {
    inner: SdkTracerProvider,
    processor: Arc<SnapshotSpanProcessor>,
}

impl TestTracerProvider {
    /// Creates a new test tracer provider with the given callback.
    pub fn new(callback: SnapshotCallback) -> Self {
        let processor = Arc::new(SnapshotSpanProcessor::new(callback));
        let inner = SdkTracerProvider::builder()
            .with_span_processor(ArcSpanProcessor(Arc::clone(&processor)))
            .build();
        Self { inner, processor }
    }

    /// Gets a tracer from this provider.
    pub fn tracer(&self, name: &'static str) -> impl Tracer {
        self.inner.tracer(name)
    }

    /// Returns the collected spans so far.
    pub fn spans(&self) -> Vec<SerializableSpan> {
        self.processor.spans()
    }
}

impl Drop for TestTracerProvider {
    fn drop(&mut self) {
        let _ = self.inner.force_flush();
        // The processor's Drop will trigger the snapshot callback
        // We need to take the callback and invoke it manually since
        // the processor is behind an Arc
        if let Some(callback) = self.processor.callback.lock().unwrap().take() {
            let spans = std::mem::take(&mut *self.processor.spans.lock().unwrap());
            callback(spans);
        }
    }
}
