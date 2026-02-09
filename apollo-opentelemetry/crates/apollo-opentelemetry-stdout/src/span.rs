//! Stdout span exporter.

use std::sync::atomic::{AtomicBool, Ordering};

use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{SpanData, SpanExporter};

use crate::format::{OutputFormat, ResolvedFormat, should_use_color};
use crate::pretty::span::print_span;
use crate::writer::{SharedWriter, stdout_writer, write_line};

/// An exporter that writes spans to stdout.
///
/// Supports both human-readable pretty format and OTLP-compliant JSON format.
pub struct StdoutSpanExporter {
    format: ResolvedFormat,
    use_color: bool,
    writer: SharedWriter,
    is_shutdown: AtomicBool,
}

impl std::fmt::Debug for StdoutSpanExporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StdoutSpanExporter")
            .field("format", &self.format)
            .field("use_color", &self.use_color)
            .finish_non_exhaustive()
    }
}

impl StdoutSpanExporter {
    /// Create a new stdout span exporter with the specified format.
    pub fn new(format: OutputFormat) -> Self {
        Self {
            format: format.resolve(),
            use_color: should_use_color(),
            writer: stdout_writer(),
            is_shutdown: AtomicBool::new(false),
        }
    }

    /// Create a new stdout span exporter with a custom writer.
    ///
    /// Useful for testing or redirecting output.
    pub fn with_writer(format: OutputFormat, writer: SharedWriter, use_color: bool) -> Self {
        Self {
            format: format.resolve(),
            use_color,
            writer,
            is_shutdown: AtomicBool::new(false),
        }
    }

    fn export_pretty(&self, batch: &[SpanData]) {
        for span in batch {
            print_span(&self.writer, span, self.use_color);
        }
    }

    fn export_json(&self, batch: Vec<SpanData>) {
        use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
        use opentelemetry_proto::transform::trace::tonic::group_spans_by_resource_and_scope;

        let resource_spans = group_spans_by_resource_and_scope(batch, &Default::default());

        let request = ExportTraceServiceRequest { resource_spans };

        if let Ok(json) = serde_json::to_string(&request) {
            write_line(&self.writer, &json);
        }
    }
}

impl SpanExporter for StdoutSpanExporter {
    fn export(
        &self,
        batch: Vec<SpanData>,
    ) -> impl std::future::Future<Output = OTelSdkResult> + Send {
        if self.is_shutdown.load(Ordering::SeqCst) {
            return std::future::ready(Err(
                opentelemetry_sdk::error::OTelSdkError::AlreadyShutdown,
            ));
        }

        match self.format {
            ResolvedFormat::Pretty => self.export_pretty(&batch),
            ResolvedFormat::Json => self.export_json(batch),
        }
        std::future::ready(Ok(()))
    }

    fn shutdown(&mut self) -> OTelSdkResult {
        self.is_shutdown.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn force_flush(&mut self) -> OTelSdkResult {
        Ok(())
    }

    fn set_resource(&mut self, _resource: &opentelemetry_sdk::Resource) {}
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    use opentelemetry::trace::{SpanContext, SpanId, SpanKind, Status, TraceFlags, TraceId};
    use opentelemetry::{InstrumentationScope, KeyValue};
    use opentelemetry_sdk::trace::SpanData;

    use super::*;

    fn create_test_span() -> SpanData {
        let trace_id = TraceId::from_hex("00000000000000000000000000000001").unwrap();
        let span_id = SpanId::from_hex("0000000000000001").unwrap();

        SpanData {
            span_context: SpanContext::new(
                trace_id,
                span_id,
                TraceFlags::SAMPLED,
                false,
                Default::default(),
            ),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: "test-span".into(),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(100),
            attributes: vec![KeyValue::new("test.key", "test-value")],
            dropped_attributes_count: 0,
            events: Default::default(),
            links: Default::default(),
            status: Status::Ok,
            instrumentation_scope: InstrumentationScope::builder("test").build(),
        }
    }

    fn create_buffer_exporter(format: OutputFormat) -> (StdoutSpanExporter, Arc<Mutex<Vec<u8>>>) {
        let buffer: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let writer: SharedWriter = Arc::new(Mutex::new(BufferWriter(buffer.clone())));
        let exporter = StdoutSpanExporter::with_writer(format, writer, false);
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
    async fn export_json_format() {
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Json);
        let span = create_test_span();

        let result = exporter.export(vec![span]).await;
        assert!(result.is_ok());

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.contains("resourceSpans"));
        assert!(output.contains("test-span"));
    }

    #[tokio::test]
    async fn export_pretty_format() {
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Pretty);
        let span = create_test_span();

        let result = exporter.export(vec![span]).await;
        assert!(result.is_ok());

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.contains("test-span"));
        assert!(output.contains("[OK]"));
    }

    #[tokio::test]
    async fn shutdown_prevents_export() {
        let (mut exporter, _buffer) = create_buffer_exporter(OutputFormat::Json);
        let span = create_test_span();

        exporter.shutdown().unwrap();
        let result = exporter.export(vec![span]).await;
        assert!(result.is_err());
    }
}
