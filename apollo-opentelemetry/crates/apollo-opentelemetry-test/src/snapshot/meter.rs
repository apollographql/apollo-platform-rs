//! Snapshot-based test meter provider.

use std::sync::Mutex;
use std::time::Duration;

use opentelemetry::metrics::{Meter, MeterProvider};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};

use crate::ser::{SerializableMetric, collect_metrics_from_resource};

/// Callback type for metric snapshot assertion.
pub type MetricSnapshotCallback = Box<dyn FnOnce(Vec<SerializableMetric>) + Send>;

/// A test meter provider that wraps an SDK meter provider with snapshot assertion on drop.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry_test::test_meter_provider;
///
/// #[test]
/// fn test_metrics() {
///     let provider = test_meter_provider!();
///     let meter = provider.meter("my-service");
///     let counter = meter.u64_counter("requests").build();
///     counter.add(1, &[]);
///     // Snapshot asserted on drop
/// }
/// ```
pub struct TestMeterProvider {
    inner: SdkMeterProvider,
    exporter: InMemoryMetricExporter,
    callback: Mutex<Option<MetricSnapshotCallback>>,
}

impl TestMeterProvider {
    /// Creates a new test meter provider with the given callback.
    pub fn new(callback: MetricSnapshotCallback) -> Self {
        let exporter = InMemoryMetricExporter::default();
        let reader = PeriodicReader::builder(exporter.clone())
            .with_interval(Duration::from_millis(100))
            .build();
        let inner = SdkMeterProvider::builder().with_reader(reader).build();
        Self {
            inner,
            exporter,
            callback: Mutex::new(Some(callback)),
        }
    }

    /// Gets a meter from this provider.
    pub fn meter(&self, name: &'static str) -> Meter {
        self.inner.meter(name)
    }

    /// Collects and returns the current metrics.
    pub fn collect(&self) -> Vec<SerializableMetric> {
        let _ = self.inner.force_flush();
        if let Ok(resource_metrics) = self.exporter.get_finished_metrics() {
            let mut result = Vec::new();
            for rm in resource_metrics {
                collect_metrics_from_resource(&rm, &mut result);
            }
            // Sort by name for deterministic snapshots
            result.sort_by(|a, b| a.name.cmp(&b.name));
            result
        } else {
            Vec::new()
        }
    }
}

impl Drop for TestMeterProvider {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.lock().unwrap().take() {
            let metrics = self.collect();
            callback(metrics);
        }
    }
}
