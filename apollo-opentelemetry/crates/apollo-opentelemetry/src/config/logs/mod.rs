//! Logger provider configuration.
//!
//! See the [OpenTelemetry Logs SDK specification](https://opentelemetry.io/docs/specs/otel/logs/sdk/)
//! for details.

mod processor;

pub(crate) use processor::LogRecordLimitsConfig;
pub(crate) use processor::LogRecordProcessor;

use apollo_configuration::configuration;

/// Logger provider configuration.
#[configuration]
pub(crate) struct LoggerProviderConfig {
    /// Log record processors for collecting and exporting logs.
    pub(crate) processors: Vec<LogRecordProcessor>,

    /// Log record limits.
    #[config(default)]
    pub(crate) limits: LogRecordLimitsConfig,
}
