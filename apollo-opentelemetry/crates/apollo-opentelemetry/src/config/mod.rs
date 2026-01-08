//! OpenTelemetry configuration structures.
//!
//! Configuration following the OpenTelemetry Configuration file format (v1.0-rc.3).

use apollo_configuration::configuration;
use apollo_redaction::Redacted;
use apollo_redaction::strategy::First4Redactor;

pub mod exporters;
pub mod headers;
mod propagator;
mod resource;
mod sampler;

pub use exporters::*;
pub use headers::HeaderMap;
pub use propagator::{Propagator, PropagatorConfig};
pub use resource::{AttributeValue, ResourceAttribute, ResourceConfig};
pub use sampler::{
    ParentBasedSamplerConfig, RootSamplerConfig, SamplerConfig, TraceIdRatioSamplerConfig,
};

/// A redacted API key that shows the first 4 characters for identification.
pub type RedactedApiKey = Redacted<String, First4Redactor>;

/// Top-level OpenTelemetry configuration following the OTEL configuration file format.
///
/// This is the root configuration structure that can be loaded from YAML/JSON files.
#[configuration]
pub struct OpenTelemetryConfig {
    /// File format version (e.g., "1.0-rc.3").
    #[config(required, skip_validate)]
    pub file_format: String,

    /// Disable the SDK entirely. When true, no telemetry is collected or exported.
    #[config(default = false)]
    pub disabled: bool,

    /// Resource configuration - identifies the entity producing telemetry.
    pub resource: ResourceConfig,

    /// Propagator configuration - controls trace context propagation.
    pub propagator: PropagatorConfig,

    /// Tracer provider configuration - controls trace collection and export.
    pub tracer_provider: TracerProviderConfig,

    /// Logger provider configuration - controls log collection and export.
    pub logger_provider: LoggerProviderConfig,

    /// Meter provider configuration - controls metrics collection and export.
    pub meter_provider: MeterProviderConfig,
}

/// Tracer provider configuration.
#[configuration]
pub struct TracerProviderConfig {
    /// Span processors handle the lifecycle of spans.
    pub processors: Vec<SpanProcessorConfig>,

    /// Span limits to protect against runaway telemetry.
    pub limits: SpanLimitsConfig,

    /// Sampler configuration for trace sampling.
    pub sampler: SamplerConfig,
}

/// Span processor configuration.
#[configuration]
pub enum SpanProcessorConfig {
    /// Batch processor with background export.
    Batch(BatchSpanProcessorConfig),

    /// Simple processor with synchronous export.
    Simple(SimpleSpanProcessorConfig),

    /// Rate-limited processor (Apollo extension).
    RateLimited(RateLimitedSpanProcessorConfig),
}

/// Batch span processor configuration.
#[configuration]
pub struct BatchSpanProcessorConfig {
    /// Export interval in milliseconds.
    #[config(default = 5000)]
    pub schedule_delay: u64,

    /// Export timeout in milliseconds.
    #[config(default = 30000)]
    pub export_timeout: u64,

    /// Maximum queue size.
    #[config(default = 2048)]
    pub max_queue_size: usize,

    /// Maximum batch size.
    #[config(default = 512)]
    pub max_export_batch_size: usize,

    /// Exporter configuration.
    #[config(required)]
    pub exporter: SpanExporterConfig,
}

/// Simple span processor configuration.
#[configuration]
pub struct SimpleSpanProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub exporter: SpanExporterConfig,
}

/// Rate-limited span processor configuration (Apollo extension).
///
/// Combines rate limiting with batch processing to prevent cost overruns.
#[configuration]
pub struct RateLimitedSpanProcessorConfig {
    /// Maximum spans per second.
    #[config(default = 500)]
    pub max_rate: u32,

    /// Export interval in milliseconds.
    #[config(default = 5000)]
    pub schedule_delay: u64,

    /// Export timeout in milliseconds.
    #[config(default = 30000)]
    pub export_timeout: u64,

    /// Maximum queue size.
    #[config(default = 2048)]
    pub max_queue_size: usize,

    /// Maximum batch size.
    #[config(default = 512)]
    pub max_export_batch_size: usize,

    /// Exporter configuration.
    #[config(required)]
    pub exporter: SpanExporterConfig,
}

/// Span exporter configuration.
#[configuration]
pub enum SpanExporterConfig {
    /// OTLP HTTP exporter.
    OtlpHttp(OtlpHttpExporterConfig),

    /// OTLP gRPC exporter.
    #[cfg(feature = "otlp")]
    OtlpGrpc(OtlpGrpcExporterConfig),

    /// Console/stdout exporter.
    Console(ConsoleExporterConfig),

    /// Datadog native exporter.
    #[cfg(feature = "datadog")]
    DatadogNative(DatadogNativeExporterConfig),

    /// Datadog OTLP exporter.
    #[cfg(feature = "datadog")]
    DatadogOtlp(DatadogOtlpExporterConfig),

    /// Grafana Cloud exporter.
    #[cfg(feature = "grafana")]
    Grafana(GrafanaExporterConfig),

    /// Honeycomb exporter.
    #[cfg(feature = "honeycomb")]
    Honeycomb(HoneycombExporterConfig),

    /// New Relic exporter.
    #[cfg(feature = "newrelic")]
    Newrelic(NewRelicExporterConfig),

    /// AWS X-Ray exporter.
    #[cfg(feature = "aws")]
    Aws(AwsExporterConfig),

    /// GCP Cloud Trace exporter.
    #[cfg(feature = "gcp")]
    Gcp(GcpExporterConfig),
}

/// Span limits configuration.
///
/// Limits protect against erroneous code that adds excessive attributes, events,
/// or links to spans. When limits are exceeded, the excess items are dropped.
#[configuration]
#[derive(Copy)]
pub struct SpanLimitsConfig {
    /// Maximum number of attributes per span.
    #[config(default = 128)]
    pub attribute_count_limit: u32,

    /// Maximum number of events per span.
    #[config(default = 128)]
    pub event_count_limit: u32,

    /// Maximum number of links per span.
    #[config(default = 128)]
    pub link_count_limit: u32,

    /// Maximum number of attributes per event.
    #[config(default = 128)]
    pub attribute_per_event_count_limit: u32,

    /// Maximum number of attributes per link.
    #[config(default = 128)]
    pub attribute_per_link_count_limit: u32,
}

impl From<SpanLimitsConfig> for opentelemetry_sdk::trace::SpanLimits {
    fn from(config: SpanLimitsConfig) -> Self {
        Self {
            max_attributes_per_span: config.attribute_count_limit,
            max_events_per_span: config.event_count_limit,
            max_links_per_span: config.link_count_limit,
            max_attributes_per_event: config.attribute_per_event_count_limit,
            max_attributes_per_link: config.attribute_per_link_count_limit,
        }
    }
}

/// Logger provider configuration.
#[configuration]
pub struct LoggerProviderConfig {
    /// Log processors handle the lifecycle of log records.
    pub processors: Vec<LogProcessorConfig>,

    /// Log record limits.
    pub limits: LogLimitsConfig,
}

/// Log processor configuration.
#[configuration]
pub enum LogProcessorConfig {
    /// Batch processor with background export.
    Batch(BatchLogProcessorConfig),

    /// Simple processor with synchronous export.
    Simple(SimpleLogProcessorConfig),

    /// Rate-limited processor (Apollo extension).
    RateLimited(RateLimitedLogProcessorConfig),
}

/// Batch log processor configuration.
#[configuration]
pub struct BatchLogProcessorConfig {
    /// Export interval in milliseconds.
    #[config(default = 1000)]
    pub schedule_delay: u64,

    /// Export timeout in milliseconds.
    #[config(default = 30000)]
    pub export_timeout: u64,

    /// Maximum queue size.
    #[config(default = 2048)]
    pub max_queue_size: usize,

    /// Maximum batch size.
    #[config(default = 512)]
    pub max_export_batch_size: usize,

    /// Exporter configuration.
    #[config(required)]
    pub exporter: LogExporterConfig,
}

/// Simple log processor configuration.
#[configuration]
pub struct SimpleLogProcessorConfig {
    /// Exporter configuration.
    #[config(required)]
    pub exporter: LogExporterConfig,
}

/// Rate-limited log processor configuration (Apollo extension).
///
/// Combines rate limiting with batch processing to prevent cost overruns.
#[configuration]
pub struct RateLimitedLogProcessorConfig {
    /// Maximum log records per second.
    #[config(default = 500)]
    pub max_rate: u32,

    /// Export interval in milliseconds.
    #[config(default = 1000)]
    pub schedule_delay: u64,

    /// Export timeout in milliseconds.
    #[config(default = 30000)]
    pub export_timeout: u64,

    /// Maximum queue size.
    #[config(default = 2048)]
    pub max_queue_size: usize,

    /// Maximum batch size.
    #[config(default = 512)]
    pub max_export_batch_size: usize,

    /// Exporter configuration.
    #[config(required)]
    pub exporter: LogExporterConfig,
}

/// Log exporter configuration.
#[configuration]
pub enum LogExporterConfig {
    /// OTLP HTTP exporter.
    OtlpHttp(OtlpHttpExporterConfig),

    /// OTLP gRPC exporter.
    #[cfg(feature = "otlp")]
    OtlpGrpc(OtlpGrpcExporterConfig),

    /// Console/stdout exporter.
    Console(ConsoleExporterConfig),

    /// Datadog native exporter.
    #[cfg(feature = "datadog")]
    DatadogNative(DatadogNativeExporterConfig),

    /// Datadog OTLP exporter.
    #[cfg(feature = "datadog")]
    DatadogOtlp(DatadogOtlpExporterConfig),

    /// Grafana Cloud exporter.
    #[cfg(feature = "grafana")]
    Grafana(GrafanaExporterConfig),

    /// Honeycomb exporter.
    #[cfg(feature = "honeycomb")]
    Honeycomb(HoneycombExporterConfig),

    /// New Relic exporter.
    #[cfg(feature = "newrelic")]
    Newrelic(NewRelicExporterConfig),

    /// AWS CloudWatch Logs exporter.
    #[cfg(feature = "aws")]
    AwsLogs(AwsLogsExporterConfig),
}

/// Log record limits configuration.
#[configuration]
#[derive(Copy)]
pub struct LogLimitsConfig {
    /// Maximum number of attributes per log record.
    #[config(default = 128)]
    pub attribute_count_limit: u32,
}

/// Meter provider configuration.
#[configuration]
pub struct MeterProviderConfig {
    /// Metric readers periodically collect and export metrics.
    pub readers: Vec<MetricReaderConfig>,

    /// View configurations for customizing metric collection and aggregation.
    pub views: Vec<MetricViewConfig>,
}

/// Metric reader configuration.
#[configuration]
pub enum MetricReaderConfig {
    /// Periodic metric reader with background export.
    Periodic(PeriodicMetricReaderConfig),
}

/// Periodic metric reader configuration.
#[configuration]
pub struct PeriodicMetricReaderConfig {
    /// Export interval in milliseconds.
    #[config(default = 60000)]
    pub interval: u64,

    /// Export timeout in milliseconds.
    #[config(default = 30000)]
    pub timeout: u64,

    /// Exporter configuration.
    #[config(required)]
    pub exporter: MetricExporterConfig,
}

/// Metric exporter configuration.
#[configuration]
pub enum MetricExporterConfig {
    /// OTLP HTTP exporter.
    OtlpHttp(OtlpHttpExporterConfig),

    /// OTLP gRPC exporter.
    #[cfg(feature = "otlp")]
    OtlpGrpc(OtlpGrpcExporterConfig),

    /// Console/stdout exporter.
    Console(ConsoleExporterConfig),

    /// Datadog native exporter.
    #[cfg(feature = "datadog")]
    DatadogNative(DatadogNativeExporterConfig),

    /// Datadog OTLP exporter.
    #[cfg(feature = "datadog")]
    DatadogOtlp(DatadogOtlpExporterConfig),

    /// Grafana Cloud exporter.
    #[cfg(feature = "grafana")]
    Grafana(GrafanaExporterConfig),

    /// Honeycomb exporter.
    #[cfg(feature = "honeycomb")]
    Honeycomb(HoneycombExporterConfig),

    /// New Relic exporter.
    #[cfg(feature = "newrelic")]
    Newrelic(NewRelicExporterConfig),
}

/// Configuration for a metric view.
///
/// Views allow customizing how metrics are collected and aggregated.
#[configuration]
pub struct MetricViewConfig {
    /// Name pattern to match instruments (supports wildcards).
    #[config(skip_validate)]
    pub instrument_name: Option<String>,

    /// Instrument type to match.
    pub instrument_type: Option<InstrumentType>,

    /// Meter name pattern to match.
    #[config(skip_validate)]
    pub meter_name: Option<String>,

    /// Override the metric name.
    #[config(skip_validate)]
    pub name: Option<String>,

    /// Override the metric description.
    #[config(skip_validate)]
    pub description: Option<String>,

    /// Override the aggregation type.
    pub aggregation: Option<AggregationType>,

    /// Attribute keys to keep (drop all others).
    #[config(skip_validate)]
    pub allowed_attribute_keys: Option<Vec<String>>,
}

/// OpenTelemetry instrument type.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum InstrumentType {
    /// Counter - monotonically increasing value.
    Counter,
    /// UpDownCounter - value that can increase or decrease.
    UpDownCounter,
    /// Histogram - distribution of values.
    Histogram,
    /// Gauge - instantaneous value.
    Gauge,
    /// ObservableCounter - async counter.
    ObservableCounter,
    /// ObservableUpDownCounter - async up/down counter.
    ObservableUpDownCounter,
    /// ObservableGauge - async gauge.
    ObservableGauge,
}

/// Aggregation type for metrics.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum AggregationType {
    /// Drop aggregation - discard all measurements.
    Drop,
    /// Default aggregation based on instrument type.
    Default,
    /// Sum aggregation.
    Sum,
    /// Last value aggregation.
    LastValue,
    /// Explicit bucket histogram with default boundaries.
    ExplicitBucketHistogram,
}

/// Log output format for console exporter.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Automatically detect format based on terminal.
    /// Uses Pretty if stdout is a TTY, JSON otherwise.
    #[config(default)]
    Auto,
    /// JSON format.
    Json,
    /// Pretty-printed format with colors.
    Pretty,
}

/// Log formatter configuration options for console output.
#[configuration]
#[derive(Copy)]
pub struct LogFormatterConfig {
    /// Include log record attributes in output.
    #[config(default = true)]
    pub include_attributes: bool,

    /// Include resource attributes in output.
    #[config(default = true)]
    pub include_resource: bool,

    /// Include trace context (trace_id, span_id) in output.
    #[config(default = true)]
    pub include_trace_context: bool,

    /// Include timestamp in output.
    #[config(default = true)]
    pub include_timestamp: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::parse_yaml;

    #[test]
    fn parses_minimal_config() {
        let yaml = r#"
file_format: "1.0-rc.3"
"#;
        let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default()).unwrap();
        assert_eq!(config.file_format, "1.0-rc.3");
        assert!(!config.disabled);
    }

    #[test]
    fn parses_full_config() {
        let yaml = r#"
file_format: "1.0-rc.3"
disabled: false

resource:
  attributes:
    - name: service.name
      value: "my-service"
    - name: deployment.environment
      value: "production"

propagator:
  composite:
    - tracecontext
    - baggage

tracer_provider:
  processors:
    - batch:
        exporter:
          console: {}
  sampler:
    parent_based:
      root:
        trace_id_ratio_based:
          ratio: 0.1
  limits:
    attribute_count_limit: 128

logger_provider:
  processors:
    - batch:
        exporter:
          console: {}

meter_provider:
  readers:
    - periodic:
        interval: 60000
        exporter:
          console: {}
"#;
        let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default()).unwrap();
        assert_eq!(config.file_format, "1.0-rc.3");
        assert!(!config.disabled);
        assert_eq!(config.resource.attributes.len(), 2);
        assert_eq!(config.propagator.composite.len(), 2);
        assert_eq!(config.tracer_provider.processors.len(), 1);
        assert_eq!(config.logger_provider.processors.len(), 1);
        assert_eq!(config.meter_provider.readers.len(), 1);
    }

    #[test]
    fn parses_rate_limited_processor() {
        let yaml = r#"
file_format: "1.0-rc.3"

tracer_provider:
  processors:
    - rate_limited:
        max_rate: 500
        exporter:
          console: {}
"#;
        let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default()).unwrap();
        match &config.tracer_provider.processors[0] {
            SpanProcessorConfig::RateLimited(rl) => {
                assert_eq!(rl.max_rate, 500);
            }
            _ => panic!("Expected RateLimited processor"),
        }
    }

    #[test]
    fn json_schema() {
        insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<
            OpenTelemetryConfig,
        >());
    }
}
