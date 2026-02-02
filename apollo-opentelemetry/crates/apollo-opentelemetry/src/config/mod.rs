//! Top-level OpenTelemetry configuration.

mod attribute_limits;
pub(crate) mod exporters;
pub(crate) mod logs;
pub(crate) mod metrics;
mod propagator;
mod resource;
pub(crate) mod traces;

#[cfg(test)]
mod tests;

use attribute_limits::AttributeLimitsConfig;
pub(crate) use exporters::LogExporter;
pub(crate) use exporters::MetricExporter;
pub(crate) use exporters::SpanExporter;
#[cfg(feature = "otlp")]
pub(crate) use logs::LogRecordProcessor;
#[cfg(feature = "otlp")]
pub(crate) use metrics::MetricReader;
#[cfg(feature = "otlp")]
pub(crate) use traces::SpanProcessor;
use logs::LoggerProviderConfig;
use metrics::MeterProviderConfig;
use propagator::PropagatorConfig;
use resource::ResourceConfig;
use traces::TracerProviderConfig;

use apollo_configuration::configuration;

/// Top-level OpenTelemetry configuration.
///
/// This structure follows the OTel declarative configuration standard with
/// first-class enum variants for exporters.
#[configuration]
pub struct OpenTelemetryConfig {
    /// Schema version (e.g., "1.0-rc.1").
    pub(crate) file_format: Option<String>,

    /// When true, the SDK is disabled.
    pub(crate) disabled: Option<bool>,

    /// Internal SDK logger severity threshold.
    pub(crate) log_level: Option<LogLevel>,

    /// Global attribute constraints.
    pub(crate) attribute_limits: Option<AttributeLimitsConfig>,

    /// Service identity attributes.
    pub(crate) resource: Option<ResourceConfig>,

    /// Context propagation configuration.
    pub(crate) propagator: Option<PropagatorConfig>,

    /// Span collection and export.
    pub(crate) tracer_provider: Option<TracerProviderConfig>,

    /// Metric collection and export.
    pub(crate) meter_provider: Option<MeterProviderConfig>,

    /// Log collection and export.
    pub(crate) logger_provider: Option<LoggerProviderConfig>,
}

/// Log level for SDK internal logging.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}
