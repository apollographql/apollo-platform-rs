use apollo_configuration::configuration;

use crate::metrics::MetricsConfig;
use crate::spans::SpanConfig;

/// Configuration for HTTP server telemetry.
///
/// Construct via [`Default::default()`] for all-defaults, or via
/// [`apollo_configuration::parse_yaml`] to load from YAML.
///
/// # Example — YAML
///
/// ```yaml
/// spans:
///   request_body_size: true
///   response_body_size: true
///   response_headers:
///     - x-request-id
/// metrics:
///   request_body_size: true
///   response_body_size: true
/// ```
#[non_exhaustive]
#[configuration]
pub struct HttpServerTelemetryConfig {
    /// Span-level configuration.
    pub(crate) spans: SpanConfig,
    /// Metrics-level configuration.
    pub(crate) metrics: MetricsConfig,
}
