//! OpenTelemetry configuration.

pub(crate) mod exporters;
pub(crate) mod logs;
pub(crate) mod metrics;
pub(crate) mod traces;

pub(crate) use exporters::LogExporter;
pub(crate) use exporters::MetricExporter;
pub(crate) use exporters::SpanExporter;
pub(crate) use logs::LoggerProviderConfig;
pub(crate) use metrics::MeterProviderConfig;
pub(crate) use traces::TracerProviderConfig;
