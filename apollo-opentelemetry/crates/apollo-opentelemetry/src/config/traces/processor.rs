//! Span processor configuration.
//!
//! See the [OpenTelemetry Tracing SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/)
//! for details on processor behavior and defaults.

use apollo_configuration::configuration;

use crate::config::SpanExporter;

/// Span processor configuration.
#[configuration]
pub(crate) enum SpanProcessor {
    /// Batch processor that collects spans and exports them in batches.
    Batch(BatchSpanProcessorConfig),
    /// Simple processor that exports each span immediately.
    Simple(SimpleSpanProcessorConfig),
}

/// Batch span processor configuration.
///
/// Batches spans and exports them periodically or when the batch reaches
/// a size threshold. See the [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor)
/// for details.
#[configuration]
pub(crate) struct BatchSpanProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: SpanExporter,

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

    /// Maximum number of spans per batch.
    ///
    /// Default: 512 per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 512)]
    pub(crate) max_export_batch_size: u32,

    /// Maximum queue size for pending spans.
    ///
    /// Default: 2048 per [SDK specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#batching-processor).
    #[config(default = 2048)]
    pub(crate) max_queue_size: u32,
}

/// Simple span processor configuration.
///
/// Exports each span immediately as it ends.
#[configuration]
pub(crate) struct SimpleSpanProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub(crate) exporter: SpanExporter,
}

/// Span limits configuration.
///
/// See the [span limits specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#span-limits)
/// and [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits)
/// for details.
#[configuration]
pub(crate) struct SpanLimitsConfig {
    /// Maximum number of attributes per span.
    ///
    /// Default: 128 per [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits).
    #[config(default = 128)]
    pub(crate) attribute_count_limit: u32,

    /// Maximum length of string attribute values. No limit by default.
    ///
    /// Per the [attribute limits specification](https://opentelemetry.io/docs/specs/otel/common/#attribute-limits),
    /// there is no default length limit.
    pub(crate) attribute_value_length_limit: Option<u32>,

    /// Maximum number of events per span.
    ///
    /// Default: 128 per [span limits specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#span-limits).
    #[config(default = 128)]
    pub(crate) event_count_limit: u32,

    /// Maximum number of links per span.
    ///
    /// Default: 128 per [span limits specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#span-limits).
    #[config(default = 128)]
    pub(crate) link_count_limit: u32,

    /// Maximum number of attributes per event.
    ///
    /// Default: 128 per [span limits specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#span-limits).
    #[config(default = 128)]
    pub(crate) event_attribute_count_limit: u32,

    /// Maximum number of attributes per link.
    ///
    /// Default: 128 per [span limits specification](https://opentelemetry.io/docs/specs/otel/trace/sdk/#span-limits).
    #[config(default = 128)]
    pub(crate) link_attribute_count_limit: u32,
}
