use apollo_configuration::configuration;

use crate::metrics::MetricsConfig;
use crate::spans::SpanConfig;

/// Configuration for HTTP server telemetry.
#[non_exhaustive]
#[configuration]
pub struct HttpServerTelemetryConfig {
    /// Span-level configuration.
    pub(crate) spans: SpanConfig,
    /// Metrics-level configuration.
    pub(crate) metrics: MetricsConfig,
}
