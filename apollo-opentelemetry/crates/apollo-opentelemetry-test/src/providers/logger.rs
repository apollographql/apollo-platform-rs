//! Runtime-aware logger provider for test isolation.

use std::borrow::Cow;

use opentelemetry::InstrumentationScope;
use opentelemetry::logs::{Logger, LoggerProvider, Severity};
use opentelemetry_sdk::logs::{SdkLogRecord, SdkLoggerProvider};

use super::get_test_providers;

/// A logger provider that dispatches to test-specific providers based on context.
///
/// When a test context is active (registered via `TelemetryContext`), loggers are
/// obtained from that test's isolated `SdkLoggerProvider`. Otherwise, loggers
/// come from a fallback provider (logs will be discarded).
#[derive(Debug, Clone)]
pub(crate) struct TestScopedLoggerProvider {
    fallback: SdkLoggerProvider,
}

impl Default for TestScopedLoggerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TestScopedLoggerProvider {
    /// Create a new runtime-aware logger provider.
    pub fn new() -> Self {
        // Fallback provider with no processors - logs are discarded
        let fallback = SdkLoggerProvider::builder().build();
        Self { fallback }
    }
}

impl LoggerProvider for TestScopedLoggerProvider {
    type Logger = TestScopedLogger;

    fn logger(&self, name: impl Into<Cow<'static, str>>) -> Self::Logger {
        let name = name.into();
        TestScopedLogger {
            scope: InstrumentationScope::builder(name).build(),
            fallback: self.fallback.clone(),
        }
    }

    fn logger_with_scope(&self, scope: InstrumentationScope) -> Self::Logger {
        TestScopedLogger {
            scope,
            fallback: self.fallback.clone(),
        }
    }
}

/// A logger that dispatches to test-specific loggers based on thread context.
#[derive(Debug, Clone)]
pub(crate) struct TestScopedLogger {
    scope: InstrumentationScope,
    fallback: SdkLoggerProvider,
}

impl Logger for TestScopedLogger {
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

    fn event_enabled(&self, _level: Severity, _target: &str, _name: Option<&str>) -> bool {
        true
    }
}
