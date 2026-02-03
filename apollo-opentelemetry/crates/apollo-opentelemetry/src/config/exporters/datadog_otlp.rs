//! Datadog OTLP direct intake exporter configuration.
//!
//! This exporter sends telemetry directly to Datadog's OTLP intake endpoints
//! without requiring the Datadog Agent.
//!
//! See [Datadog OTLP Intake](https://docs.datadoghq.com/opentelemetry/setup/otlp_ingest/)
//! for details.

use apollo_configuration::configuration;
use apollo_redaction::Redacted;

use super::datadog::DatadogSite;
use super::otlp::{Compression, TlsConfig};

/// Datadog OTLP direct intake exporter configuration.
///
/// Sends telemetry directly to Datadog's OTLP intake endpoints (agentless).
/// Uses HTTP only with site-specific endpoints:
/// - traces: `https://trace-otlp.intake.{site}/api/v0.2/traces`
/// - metrics: `https://api.{site}/api/v2/otlp/v1/metrics`
/// - logs: `https://http-intake.logs.{site}/api/v2/otlp/v1/logs`
#[configuration]
pub(crate) struct DatadogOtlpExporterConfig {
    /// Datadog API key.
    #[config(required)]
    pub(crate) api_key: Redacted<String>,

    /// Datadog site region.
    pub(crate) site: DatadogSite,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the site-based endpoint. Signal-specific paths
    /// are still appended automatically.
    pub(crate) endpoint: Option<String>,

    /// Compression algorithm.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_datadog_otlp_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp:
                            api_key: test-api-key
                            site: datadoghq.eu
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert!(!provider.processors.is_empty());
    }
}
