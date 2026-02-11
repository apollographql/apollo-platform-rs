//! Stdout metric exporter.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::metrics::Temporality;
use opentelemetry_sdk::metrics::data::ResourceMetrics;
use opentelemetry_sdk::metrics::exporter::PushMetricExporter;

use crate::format::{OutputFormat, ResolvedFormat, should_use_color_stdout};
use crate::writer::{SharedWriter, stdout_writer, write_line};

/// An exporter that writes metrics to stdout.
///
/// Supports both human-readable pretty format and OTLP-compliant JSON format.
pub struct StdoutMetricExporter {
    format: ResolvedFormat,
    use_color: bool,
    writer: SharedWriter,
    is_shutdown: AtomicBool,
    temporality: Temporality,
}

impl std::fmt::Debug for StdoutMetricExporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StdoutMetricExporter")
            .field("format", &self.format)
            .field("use_color", &self.use_color)
            .field("temporality", &self.temporality)
            .finish_non_exhaustive()
    }
}

impl StdoutMetricExporter {
    /// Create a new stdout metric exporter with the specified format.
    pub fn new(format: OutputFormat) -> Self {
        Self {
            format: format.resolve(),
            use_color: should_use_color_stdout(),
            writer: stdout_writer(),
            is_shutdown: AtomicBool::new(false),
            temporality: Temporality::Cumulative,
        }
    }

    /// Create a new stdout metric exporter with a custom writer.
    ///
    /// Useful for testing or redirecting output.
    pub fn with_writer(format: OutputFormat, writer: SharedWriter, use_color: bool) -> Self {
        Self {
            format: format.resolve(),
            use_color,
            writer,
            is_shutdown: AtomicBool::new(false),
            temporality: Temporality::Cumulative,
        }
    }

    /// Set the temporality preference for this exporter.
    pub fn with_temporality(mut self, temporality: Temporality) -> Self {
        self.temporality = temporality;
        self
    }

    fn export_pretty(&self, metrics: &ResourceMetrics) {
        use crate::pretty_metric::print_resource_metrics;
        print_resource_metrics(&self.writer, metrics, self.use_color);
    }

    fn export_json(&self, metrics: &ResourceMetrics) {
        use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;

        let request: ExportMetricsServiceRequest = metrics.into();

        if let Ok(json) = serde_json::to_string(&request) {
            write_line(&self.writer, &json);
        }
    }
}

impl PushMetricExporter for StdoutMetricExporter {
    fn export(
        &self,
        metrics: &ResourceMetrics,
    ) -> impl std::future::Future<Output = OTelSdkResult> + Send {
        if self.is_shutdown.load(Ordering::SeqCst) {
            return std::future::ready(Err(
                opentelemetry_sdk::error::OTelSdkError::AlreadyShutdown,
            ));
        }

        match self.format {
            ResolvedFormat::Pretty => self.export_pretty(metrics),
            ResolvedFormat::Json => self.export_json(metrics),
        }
        std::future::ready(Ok(()))
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        self.is_shutdown.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn temporality(&self) -> Temporality {
        self.temporality
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use opentelemetry_sdk::metrics::data::ResourceMetrics;

    use super::*;

    fn create_buffer_exporter(format: OutputFormat) -> (StdoutMetricExporter, Arc<Mutex<Vec<u8>>>) {
        let buffer: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(BufferWriter(buffer.clone()));
        let exporter = StdoutMetricExporter::with_writer(format, writer, false);
        (exporter, buffer)
    }

    struct BufferWriter(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for BufferWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn export_empty_metrics_json() {
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Json);
        let metrics = ResourceMetrics::default();

        let result = exporter.export(&metrics).await;
        assert!(result.is_ok());

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.contains("resourceMetrics"));
    }

    #[tokio::test]
    async fn export_empty_metrics_pretty() {
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Pretty);
        let metrics = ResourceMetrics::default();

        let result = exporter.export(&metrics).await;
        assert!(result.is_ok());

        // Empty metrics should produce no output in pretty format
        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.is_empty());
    }

    #[tokio::test]
    async fn shutdown_prevents_export() {
        let (exporter, _buffer) = create_buffer_exporter(OutputFormat::Json);
        let metrics = ResourceMetrics::default();

        exporter.shutdown().unwrap();
        let result = exporter.export(&metrics).await;
        assert!(result.is_err());
    }

    #[test]
    fn temporality_default_is_cumulative() {
        let exporter = StdoutMetricExporter::new(OutputFormat::Json);
        assert_eq!(exporter.temporality(), Temporality::Cumulative);
    }

    #[test]
    fn temporality_can_be_customized() {
        let exporter =
            StdoutMetricExporter::new(OutputFormat::Json).with_temporality(Temporality::Delta);
        assert_eq!(exporter.temporality(), Temporality::Delta);
    }
}
