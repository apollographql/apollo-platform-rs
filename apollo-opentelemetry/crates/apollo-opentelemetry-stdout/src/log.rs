//! Stdout log exporter.

use std::sync::atomic::{AtomicBool, Ordering};

use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::{LogBatch, LogExporter};

use crate::format::{OutputFormat, ResolvedFormat, should_use_color_stdout};
use crate::pretty::log::print_log_record;
use crate::writer::{SharedWriter, stdout_writer};

/// An exporter that writes log records to stdout.
///
/// Supports both human-readable pretty format and OTLP-compliant JSON format.
pub struct StdoutLogExporter {
    format: ResolvedFormat,
    use_color: bool,
    writer: SharedWriter,
    is_shutdown: AtomicBool,
}

impl std::fmt::Debug for StdoutLogExporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StdoutLogExporter")
            .field("format", &self.format)
            .field("use_color", &self.use_color)
            .finish_non_exhaustive()
    }
}

impl StdoutLogExporter {
    /// Create a new stdout log exporter with the specified format.
    pub fn new(format: OutputFormat) -> Self {
        Self {
            format: format.resolve(),
            use_color: should_use_color_stdout(),
            writer: stdout_writer(),
            is_shutdown: AtomicBool::new(false),
        }
    }

    /// Create a new stdout log exporter with a custom writer.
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

    fn export_pretty(&self, batch: LogBatch<'_>) {
        for (record, scope) in batch.iter() {
            print_log_record(&self.writer, record, scope, self.use_color);
        }
    }

    fn export_json(&self, batch: LogBatch<'_>) {
        use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
        use opentelemetry_proto::transform::logs::tonic::group_logs_by_resource_and_scope;

        let resource_logs = group_logs_by_resource_and_scope(&batch, &Default::default());

        let request = ExportLogsServiceRequest { resource_logs };

        if let Ok(json) = serde_json::to_string(&request) {
            self.writer.print_line(&json);
        }
    }
}

impl LogExporter for StdoutLogExporter {
    fn export(
        &self,
        batch: LogBatch<'_>,
    ) -> impl std::future::Future<Output = OTelSdkResult> + Send {
        if self.is_shutdown.load(Ordering::SeqCst) {
            return std::future::ready(Err(
                opentelemetry_sdk::error::OTelSdkError::AlreadyShutdown,
            ));
        }

        match self.format {
            ResolvedFormat::Pretty => self.export_pretty(batch),
            ResolvedFormat::Json => self.export_json(batch),
        }
        std::future::ready(Ok(()))
    }

    fn shutdown(&self) -> OTelSdkResult {
        self.is_shutdown.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn set_resource(&mut self, _resource: &opentelemetry_sdk::Resource) {}
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use opentelemetry::InstrumentationScope;
    use opentelemetry::logs::LogRecord;
    use opentelemetry_sdk::logs::{LogBatch, SdkLoggerProvider};

    use super::*;

    fn create_buffer_exporter(format: OutputFormat) -> (StdoutLogExporter, Arc<Mutex<Vec<u8>>>) {
        let buffer: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(BufferWriter(buffer.clone()));
        let exporter = StdoutLogExporter::with_writer(format, writer, false);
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
        // Use the SDK logger provider to create valid log records
        use opentelemetry::logs::{Logger, LoggerProvider, Severity};
        use std::time::SystemTime;

        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("test");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Info);
        record.set_body("Test log message".into());
        record.set_timestamp(SystemTime::now());
        record.set_observed_timestamp(SystemTime::now());

        let scope = InstrumentationScope::builder("test").build();
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Json);

        let logs = [(&record, &scope)];
        let batch = LogBatch::new(&logs);
        let result = exporter.export(batch).await;
        assert!(result.is_ok());

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.contains("resourceLogs"));
    }

    #[tokio::test]
    async fn export_pretty_format() {
        use opentelemetry::logs::{Logger, LoggerProvider, Severity};

        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("test");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Info);
        record.set_body("Test log message".into());

        let scope = InstrumentationScope::builder("test").build();
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Pretty);

        let logs = [(&record, &scope)];
        let batch = LogBatch::new(&logs);
        let result = exporter.export(batch).await;
        assert!(result.is_ok());

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(output.contains("Test log message"));
        assert!(output.contains("[INFO]"));
    }

    #[tokio::test]
    async fn export_json_with_code_location() {
        use opentelemetry::logs::{LogRecord, Logger, LoggerProvider, Severity};
        use std::time::SystemTime;

        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("my-service");
        let mut record = logger.create_log_record();
        record.set_severity_number(Severity::Error);
        record.set_body("something failed".into());
        record.set_observed_timestamp(SystemTime::now());
        record.add_attribute("code.namespace", "my_crate::module");
        record.add_attribute("code.lineno", 99i64);

        let scope = InstrumentationScope::builder("my-service").build();
        let (exporter, buffer) = create_buffer_exporter(OutputFormat::Json);

        let logs = [(&record, &scope)];
        let batch = LogBatch::new(&logs);
        exporter.export(batch).await.unwrap();

        let output = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        assert!(
            output.contains("code.namespace"),
            "module not in JSON: {output}"
        );
        assert!(
            output.contains("my_crate::module"),
            "module value not in JSON: {output}"
        );
        assert!(
            output.contains("code.lineno"),
            "line number key not in JSON: {output}"
        );
        assert!(
            output.contains("99"),
            "line number value not in JSON: {output}"
        );
    }

    #[tokio::test]
    async fn shutdown_prevents_export() {
        use opentelemetry::logs::{Logger, LoggerProvider};

        let provider = SdkLoggerProvider::builder().build();
        let logger = provider.logger("test");
        let record = logger.create_log_record();

        let scope = InstrumentationScope::builder("test").build();
        let (exporter, _buffer) = create_buffer_exporter(OutputFormat::Json);

        exporter.shutdown().unwrap();
        let logs = [(&record, &scope)];
        let batch = LogBatch::new(&logs);
        let result = exporter.export(batch).await;
        assert!(result.is_err());
    }
}
