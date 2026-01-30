//! OpenTelemetry configuration.

pub(crate) mod attribute_limits;
pub(crate) mod exporters;
pub(crate) mod logs;
pub(crate) mod metrics;
pub(crate) mod propagator;
pub(crate) mod resource;
pub(crate) mod traces;

pub(crate) use attribute_limits::AttributeLimitsConfig;
pub(crate) use exporters::LogExporter;
pub(crate) use exporters::MetricExporter;
pub(crate) use exporters::SpanExporter;
pub(crate) use logs::LoggerProviderConfig;
pub(crate) use metrics::MeterProviderConfig;
pub(crate) use propagator::PropagatorConfig;
pub(crate) use resource::ResourceConfig;
pub(crate) use traces::TracerProviderConfig;
