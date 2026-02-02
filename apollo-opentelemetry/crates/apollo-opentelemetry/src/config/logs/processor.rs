//! Log record processor configuration.
//!
//! See the [OpenTelemetry Logs SDK specification](https://opentelemetry.io/docs/specs/otel/logs/sdk/)
//! for details on processor behavior and defaults.

use apollo_configuration::configuration;

use crate::config::LogExporter;

/// Log record processor configuration.
#[configuration]
pub(crate) enum LogRecordProcessor {
    /// Batch processor that collects log records and exports them in batches.
    Batch(BatchLogRecordProcessorConfig),
    /// Simple processor that exports each log record immediately.
    Simple(SimpleLogRecordProcessorConfig),
}

/// Batch log record processor configuration.
///
/// Batches log records and exports them periodically or when the batch reaches
/// a size threshold. See the [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor)
/// for details (logs follow the same model as traces).
#[configuration]
pub(crate) struct BatchLogRecordProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: LogExporter,

    /// Maximum time to wait before exporting a batch (in milliseconds).
    ///
    /// Default: 5000ms per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 5000)]
    pub(crate) schedule_delay: u64,

    /// Maximum time to wait for export to complete (in milliseconds).
    ///
    /// Default: 30000ms per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 30000)]
    pub(crate) export_timeout: u64,

    /// Maximum number of log records per batch.
    ///
    /// Default: 512 per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 512)]
    pub(crate) max_export_batch_size: u32,

    /// Maximum queue size for pending log records.
    ///
    /// Default: 2048 per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 2048)]
    pub(crate) max_queue_size: u32,
}

/// Simple log record processor configuration.
///
/// Exports each log record immediately as it is emitted.
#[configuration]
pub(crate) struct SimpleLogRecordProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: LogExporter,
}

/// Log record limits configuration.
///
/// See the [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits)
/// for details on limit behavior.
#[configuration]
pub(crate) struct LogRecordLimitsConfig {
    /// Maximum number of attributes per log record.
    ///
    /// Default: 128 per [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits).
    #[config(default = 128)]
    pub(crate) attribute_count_limit: u32,

    /// Maximum length of string attribute values. No limit by default.
    ///
    /// Per the [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits),
    /// there is no default length limit.
    pub(crate) attribute_value_length_limit: Option<u32>,
}
