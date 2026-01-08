//! Runtime-aware logger provider for test isolation.
//!
//! Uses the OpenTelemetry logging subsystem with a runtime-aware provider
//! that dispatches to test-specific logger providers based on thread context.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use opentelemetry::InstrumentationScope;
use opentelemetry::logs::{Logger, LoggerProvider};
use opentelemetry_sdk::logs::{
    InMemoryLogExporter, LogBatch, LogExporter, LogProcessor, SdkLogRecord, SdkLoggerProvider,
};

use super::get_test_providers;
use super::print::print_log_record;

/// A log processor that prints logs to stdout and forwards to an exporter.
#[derive(Debug)]
pub(crate) struct PrintingLogProcessor<E: LogExporter> {
    exporter: E,
    print_enabled: Arc<AtomicBool>,
}

impl<E: LogExporter> PrintingLogProcessor<E> {
    pub fn new(exporter: E, print_enabled: Arc<AtomicBool>) -> Self {
        Self {
            exporter,
            print_enabled,
        }
    }
}

impl<E: LogExporter + 'static> LogProcessor for PrintingLogProcessor<E> {
    fn emit(&self, record: &mut SdkLogRecord, scope: &InstrumentationScope) {
        if self.print_enabled.load(Ordering::Relaxed) {
            print_log_record(record, scope);
        }

        // Export the log record
        let log_tuple: (&SdkLogRecord, &InstrumentationScope) = (record, scope);
        let log_tuples = [log_tuple];
        let batch = LogBatch::new(&log_tuples);
        let _ = futures::executor::block_on(self.exporter.export(batch));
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

/// A logger provider that dispatches to test-specific providers based on context.
///
/// When a test context is active (registered via `TelemetryContext`), loggers are
/// obtained from that test's isolated `SdkLoggerProvider`. Otherwise, loggers
/// come from a fallback provider (logs will be discarded).
#[derive(Debug, Clone)]
pub(crate) struct RuntimeAwareLoggerProvider {
    fallback: SdkLoggerProvider,
}

impl Default for RuntimeAwareLoggerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RuntimeAwareLoggerProvider {
    /// Create a new runtime-aware logger provider.
    pub fn new() -> Self {
        // Fallback provider with no processors - logs are discarded
        let fallback = SdkLoggerProvider::builder().build();
        Self { fallback }
    }
}

impl LoggerProvider for RuntimeAwareLoggerProvider {
    type Logger = RuntimeAwareLogger;

    fn logger(&self, name: impl Into<Cow<'static, str>>) -> Self::Logger {
        let name = name.into();
        RuntimeAwareLogger {
            scope: InstrumentationScope::builder(name).build(),
            fallback: self.fallback.clone(),
        }
    }

    fn logger_with_scope(&self, scope: InstrumentationScope) -> Self::Logger {
        RuntimeAwareLogger {
            scope,
            fallback: self.fallback.clone(),
        }
    }
}

/// A logger that dispatches to test-specific loggers based on thread context.
#[derive(Debug, Clone)]
pub(crate) struct RuntimeAwareLogger {
    scope: InstrumentationScope,
    fallback: SdkLoggerProvider,
}

impl Logger for RuntimeAwareLogger {
    type LogRecord = SdkLogRecord;

    fn create_log_record(&self) -> Self::LogRecord {
        // Delegate to a real SdkLogger to create the record
        if let Some(providers) = get_test_providers() {
            let logger = providers
                .logger_provider
                .logger_with_scope(self.scope.clone());
            logger.create_log_record()
        } else {
            // No test context - use fallback just to create the record structure
            let logger = self.fallback.logger_with_scope(self.scope.clone());
            logger.create_log_record()
        }
    }

    fn emit(&self, record: Self::LogRecord) {
        // Only emit if there's an active test context, otherwise discard
        if let Some(providers) = get_test_providers() {
            let logger = providers
                .logger_provider
                .logger_with_scope(self.scope.clone());
            logger.emit(record);
        }
    }
}

/// Create a logger provider and exporter for a test context.
pub(crate) fn create_test_logger_provider(
    print_enabled: Arc<AtomicBool>,
) -> (SdkLoggerProvider, InMemoryLogExporter) {
    let log_exporter = InMemoryLogExporter::default();
    let processor = PrintingLogProcessor::new(log_exporter.clone(), print_enabled);
    let logger_provider = SdkLoggerProvider::builder()
        .with_log_processor(processor)
        .build();
    (logger_provider, log_exporter)
}
