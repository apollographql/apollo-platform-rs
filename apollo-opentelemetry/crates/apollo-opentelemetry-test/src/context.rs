//! Test context for isolated telemetry capture.

use std::collections::HashSet;
use std::io::{self, IsTerminal, Write};
use std::sync::{Arc, Mutex};

use apollo_opentelemetry_stdout::__private::SharedWriter;
use opentelemetry_sdk::logs::in_memory_exporter::LogDataWithResource;
use opentelemetry_sdk::metrics::data::ResourceMetrics;
use opentelemetry_sdk::metrics::{Instrument, Stream};
use opentelemetry_sdk::trace::SpanData;

use crate::providers::{BoxedView, TestProviderOptions, TestProviders, create_test_providers};
use crate::ser::ResourceMetrics as SnapshotResourceMetrics;
use crate::ser::metrics::Metric as SnapshotMetric;

/// A buffer for capturing telemetry output.
///
/// Use with [`TelemetryContextBuilder::with_buffer`] to capture telemetry output
/// for verification in tests.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, OutputBuffer};
/// use log::info;
///
/// let buffer = OutputBuffer::default();
/// let ctx = TelemetryContext::builder().with_buffer(buffer.clone()).build();
///
/// info!("test message");
///
/// assert!(buffer.to_string().contains("test message"));
/// ```
#[derive(Clone, Default)]
pub struct OutputBuffer(Arc<Mutex<Vec<u8>>>);

impl std::fmt::Display for OutputBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.0.lock().expect("output buffer poisoned");
        write!(f, "{}", String::from_utf8_lossy(&guard))
    }
}

impl Write for OutputBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self.0.lock().expect("output buffer poisoned");
        guard.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Builder for [`TelemetryContext`] with custom configuration.
///
/// Use [`TelemetryContext::builder()`] to create a builder, then configure
/// options like views and output, and finally call [`build()`](Self::build).
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::TelemetryContext;
/// use opentelemetry::metrics::MeterProvider;
/// use opentelemetry_sdk::metrics::{Instrument, Stream, StreamBuilder};
///
/// // Create a view that renames a metric
/// let view = |instrument: &Instrument| -> Option<Stream> {
///     if instrument.name() == "original.name" {
///         Some(StreamBuilder::default().with_name("renamed.metric").build().unwrap())
///     } else {
///         None
///     }
/// };
///
/// let ctx = TelemetryContext::builder()
///     .with_view(view)
///     .build();
///
/// // Record metrics - the view will be applied
/// let provider = opentelemetry::global::meter_provider();
/// let meter = provider.meter("test");
/// let counter = meter.u64_counter("original.name").build();
/// counter.add(1, &[]);
///
/// // The metric is captured with the renamed name
/// let metrics = ctx.metrics();
/// assert!(metrics.iter()
///     .flat_map(|rm| rm.scope_metrics())
///     .flat_map(|sm| sm.metrics())
///     .any(|m| m.name() == "renamed.metric"));
/// ```
pub struct TelemetryContextBuilder {
    output: Option<SharedWriter>,
    use_color: bool,
    views: Vec<BoxedView>,
    redacted_metrics: HashSet<String>,
}

impl Default for TelemetryContextBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryContextBuilder {
    /// Create a new builder with default settings.
    fn new() -> Self {
        Self {
            output: None,
            use_color: false,
            views: Vec::new(),
            redacted_metrics: HashSet::new(),
        }
    }

    /// Add a metric view to customize metric aggregation.
    ///
    /// Views allow you to customize how metrics are aggregated, including:
    /// - Renaming metrics
    /// - Changing descriptions
    /// - Customizing histogram bucket boundaries
    /// - Filtering attributes
    /// - Dropping metrics entirely
    ///
    /// Multiple views can be added; they are applied in order.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_opentelemetry_test::TelemetryContext;
    /// use opentelemetry_sdk::metrics::{Instrument, Stream, StreamBuilder, Aggregation};
    ///
    /// let ctx = TelemetryContext::builder()
    ///     .with_view(|instrument: &Instrument| {
    ///         if instrument.name().starts_with("http.") {
    ///             Some(StreamBuilder::default()
    ///                 .with_aggregation(Aggregation::ExplicitBucketHistogram {
    ///                     boundaries: vec![0.01, 0.1, 1.0, 10.0],
    ///                     record_min_max: true,
    ///                 })
    ///                 .build()
    ///                 .unwrap())
    ///         } else {
    ///             None
    ///         }
    ///     })
    ///     .build();
    /// ```
    #[must_use]
    pub fn with_view<F>(mut self, view: F) -> Self
    where
        F: Fn(&Instrument) -> Option<Stream> + Send + Sync + 'static,
    {
        self.views.push(Box::new(view));
        self
    }

    /// Hide the recorded values of the histogram `name` in metric snapshots.
    ///
    /// [`assert_metrics_snapshot!`](crate::assert_metrics_snapshot) then shows `[redacted]` for
    /// its `sum`, `min`, `max` and `bucket_counts`, and still shows its `count`, bounds and
    /// attributes. Use it for a histogram whose values depend on wall-clock time, such as a
    /// request duration in a test that talks over real sockets. Other metric types are shown in
    /// full.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
    /// use opentelemetry::metrics::MeterProvider;
    ///
    /// let ctx = TelemetryContext::builder()
    ///     .redact_values("request.duration")
    ///     .build();
    /// let meter = opentelemetry::global::meter_provider().meter("test");
    /// let histogram = meter
    ///     .f64_histogram("request.duration")
    ///     .with_boundaries(vec![1.0])
    ///     .build();
    /// histogram.record(0.42, &[]);
    ///
    /// assert_metrics_snapshot!(ctx, @r#"
    /// - name: request.duration
    ///   data:
    ///     type: Histogram
    ///     data_points:
    ///       - count: 1
    ///         sum: "[redacted]"
    ///         min: "[redacted]"
    ///         max: "[redacted]"
    ///         bounds:
    ///           - 1
    ///         bucket_counts: "[redacted]"
    ///     temporality: Cumulative
    /// "#);
    /// ```
    #[must_use]
    pub fn redact_values(mut self, name: impl Into<String>) -> Self {
        self.redacted_metrics.insert(name.into());
        self
    }

    /// Enable stdout output for debugging.
    ///
    /// Spans and logs are printed to stdout in real-time as they are captured.
    /// Output includes ANSI colors when stdout is a terminal.
    /// Useful for debugging tests. Run with `cargo test -- --nocapture` to see output.
    #[must_use]
    pub fn with_stdout(mut self) -> Self {
        self.output = Some(SharedWriter::Stdout);
        self.use_color = io::stdout().is_terminal();
        self
    }

    /// Enable output to a custom buffer.
    ///
    /// Spans and logs are written to the buffer in real-time.
    /// Use [`OutputBuffer`] to capture and inspect the output.
    #[must_use]
    pub fn with_buffer<W: Write + Send + 'static>(mut self, writer: W) -> Self {
        self.output = Some(SharedWriter::custom(writer));
        self.use_color = false;
        self
    }

    /// Build the telemetry context with the configured options.
    ///
    /// # Panics
    ///
    /// Panics if a `TelemetryContext` is already active on this thread.
    #[must_use]
    pub fn build(self) -> TelemetryContext {
        let providers = create_test_providers(TestProviderOptions {
            output: self.output,
            use_color: self.use_color,
            views: self.views,
        });
        TelemetryContext {
            providers,
            redacted_metrics: self.redacted_metrics,
        }
    }
}

/// A test context that captures telemetry in isolation.
///
/// Create a `TelemetryContext` at the start of your test. All spans, metrics,
/// and logs emitted on the current thread will be captured until the context
/// is dropped.
///
/// # Example
///
/// ```
/// use apollo_opentelemetry_test::TelemetryContext;
/// use log::info;
///
/// let ctx = TelemetryContext::new();
///
/// info!("hello");
///
/// assert_eq!(ctx.logs().len(), 1);
/// ```
///
/// # Thread Safety
///
/// Each thread can have at most one active `TelemetryContext`. Attempting to
/// create a second context on the same thread will panic. Tests running on
/// different threads are fully isolated.
///
/// ## Async Tasks vs Regular Threads
///
/// - **Tokio tasks** (`tokio::spawn`): Context is automatically shared. Tasks
///   within the same tokio runtime inherit the parent's telemetry context via
///   runtime ID lookup.
/// - **Regular threads** (`std::thread::spawn`): Context does **not**
///   propagate. Use unit tests for the functionality that you execute within
///   a thread.
pub struct TelemetryContext {
    providers: Arc<TestProviders>,
    redacted_metrics: HashSet<String>,
}

impl std::fmt::Debug for TelemetryContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // XXX(@goto-bus-stop): this does _a lot_ of work under the hood actually, is that a
        // problem?
        f.debug_struct("TelemetryContext")
            .field("span_count", &self.spans().len())
            .field("log_count", &self.logs().len())
            .field("metric_count", &self.metrics().len())
            .finish()
    }
}

impl Default for TelemetryContext {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryContext {
    /// Create a new telemetry context.
    ///
    /// This registers isolated providers for the current thread. All spans,
    /// metrics, and logs emitted on this thread will be captured until the
    /// context is dropped.
    ///
    /// # Panics
    ///
    /// Panics if a `TelemetryContext` is already active on this thread.
    pub fn new() -> Self {
        let providers = create_test_providers(TestProviderOptions::default());
        Self {
            providers,
            redacted_metrics: HashSet::new(),
        }
    }

    /// Create a builder for configuring a telemetry context.
    ///
    /// Use this when you need to customize the context with views or output options.
    ///
    /// # Example
    ///
    /// ```
    /// use apollo_opentelemetry_test::TelemetryContext;
    /// use opentelemetry_sdk::metrics::{Instrument, Stream, StreamBuilder};
    ///
    /// let ctx = TelemetryContext::builder()
    ///     .with_view(|_: &Instrument| None)
    ///     .with_stdout()
    ///     .build();
    /// ```
    #[must_use]
    pub fn builder() -> TelemetryContextBuilder {
        TelemetryContextBuilder::new()
    }

    // ---- Span methods ----

    /// Returns the captured spans.
    ///
    /// The spans are returned in the order they were completed.
    pub fn spans(&self) -> Vec<SpanData> {
        self.providers.collect_spans()
    }

    // ---- Log methods ----

    /// Returns the captured logs.
    ///
    /// The logs are returned in the order they were emitted.
    pub fn logs(&self) -> Vec<LogDataWithResource> {
        self.providers.collect_logs()
    }

    // ---- Metrics methods ----

    /// Returns the captured metrics.
    pub fn metrics(&self) -> Vec<ResourceMetrics> {
        self.providers.collect_metrics()
    }

    /// The captured metrics, sorted by name, with redacted values hidden.
    pub(crate) fn snapshot_metrics(&self) -> Vec<SnapshotMetric> {
        let mut metrics: Vec<SnapshotMetric> = self
            .metrics()
            .iter()
            .flat_map(|rm| SnapshotResourceMetrics::from(rm).metrics)
            .collect();
        metrics.sort_by(|a, b| a.name.cmp(&b.name));
        for metric in &mut metrics {
            if self.redacted_metrics.contains(&metric.name) {
                metric.redact_values();
            }
        }
        metrics
    }

    /// Polls until a metric with the given name appears in the captured metrics, or the timeout
    /// elapses.
    ///
    /// Useful when a metric is recorded by a background task (e.g. `tokio::spawn`) rather than
    /// inline with the code under test, so the metric may not be present immediately.
    ///
    /// After calling this, use [`assert_metric!`](crate::assert_metric) to assert the full metric
    /// value and attributes.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    /// # async fn example() {
    /// let ctx = TelemetryContext::new();
    /// // ... trigger some background work ...
    /// ctx.wait_for_metric("my.metric", Duration::from_secs(5)).await;
    /// assert_metric!(ctx, "my.metric", count: 1);
    /// # }
    /// ```
    pub async fn wait_for_metric(&self, name: &str, timeout: std::time::Duration) {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let metrics = self.metrics();
            let found = metrics.iter().any(|rm| {
                rm.scope_metrics()
                    .flat_map(|sm| sm.metrics())
                    .any(|m: &opentelemetry_sdk::metrics::data::Metric| m.name() == name)
            });
            if found {
                return;
            }
            if tokio::time::Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
}

impl Drop for TelemetryContext {
    fn drop(&mut self) {
        self.providers.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_context_creation_sync() {
        let ctx = TelemetryContext::new();
        assert_eq!(ctx.spans().len(), 0);
        assert_eq!(ctx.logs().len(), 0);
    }

    #[tokio::test]
    async fn test_context_creation_async() {
        let ctx = TelemetryContext::new();
        assert_eq!(ctx.spans().len(), 0);
        assert_eq!(ctx.logs().len(), 0);
    }

    #[test]
    #[should_panic(expected = "TelemetryContext already active")]
    fn test_nested_context_panics_sync() {
        let _ctx1 = TelemetryContext::new();
        let _ctx2 = TelemetryContext::new();
    }

    #[tokio::test]
    #[should_panic(expected = "TelemetryContext already active")]
    async fn test_nested_context_panics_async() {
        let _ctx1 = TelemetryContext::new();
        let _ctx2 = TelemetryContext::new();
    }

    #[test]
    fn test_sequential_contexts_work() {
        {
            let _ctx = TelemetryContext::new();
        }
        let _ctx = TelemetryContext::new();
    }
}
