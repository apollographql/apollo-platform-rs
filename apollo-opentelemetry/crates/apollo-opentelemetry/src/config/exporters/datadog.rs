//! Datadog exporter configuration.

use apollo_configuration::configuration;
use apollo_redaction::Redacted;

/// Datadog exporter configuration.
#[configuration]
pub(crate) struct DatadogExporterConfig {
    /// Datadog API key.
    #[config(required)]
    pub(crate) api_key: Redacted<String>,

    /// Datadog site.
    pub(crate) site: DatadogSite,

    /// Service name override.
    pub(crate) service: Option<String>,

    /// Environment name.
    pub(crate) env: Option<String>,

    /// Version string.
    pub(crate) version: Option<String>,

    /// Custom tags to add to all spans.
    pub(crate) tags: Vec<String>,
}

/// Datadog site regions.
///
/// See [Datadog Sites](https://docs.datadoghq.com/getting_started/site/) for details.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum DatadogSite {
    /// US1 (datadoghq.com) - default.
    #[config(default)]
    #[serde(rename = "datadoghq.com")]
    Us1,
    /// US3 (us3.datadoghq.com).
    #[serde(rename = "us3.datadoghq.com")]
    Us3,
    /// US5 (us5.datadoghq.com).
    #[serde(rename = "us5.datadoghq.com")]
    Us5,
    /// EU1 (datadoghq.eu).
    #[serde(rename = "datadoghq.eu")]
    Eu1,
    /// AP1 (ap1.datadoghq.com).
    #[serde(rename = "ap1.datadoghq.com")]
    Ap1,
    /// US Government (ddog-gov.com).
    #[serde(rename = "ddog-gov.com")]
    Gov,
}

impl DatadogSite {
    /// Returns the site domain.
    fn domain(&self) -> &'static str {
        match self {
            Self::Us1 => "datadoghq.com",
            Self::Us3 => "us3.datadoghq.com",
            Self::Us5 => "us5.datadoghq.com",
            Self::Eu1 => "datadoghq.eu",
            Self::Ap1 => "ap1.datadoghq.com",
            Self::Gov => "ddog-gov.com",
        }
    }

    /// Returns the OTLP traces intake endpoint.
    ///
    /// See [Datadog OTLP Intake](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
    pub(crate) fn otlp_traces_endpoint(&self) -> String {
        format!(
            "https://trace-otlp.intake.{}/api/v0.2/traces",
            self.domain()
        )
    }

    /// Returns the OTLP metrics intake endpoint.
    ///
    /// See [Datadog OTLP Intake](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
    pub(crate) fn otlp_metrics_endpoint(&self) -> String {
        format!("https://api.{}/api/v2/otlp/v1/metrics", self.domain())
    }

    /// Returns the OTLP logs intake endpoint.
    ///
    /// See [Datadog OTLP Intake](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
    pub(crate) fn otlp_logs_endpoint(&self) -> String {
        format!(
            "https://http-intake.logs.{}/api/v2/otlp/v1/logs",
            self.domain()
        )
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;
    use crate::config::OpenTelemetryConfig;

    #[test]
    fn endpoint_generation() {
        // These endpoints are dynamically generated from domain()
        assert_eq!(
            DatadogSite::Us1.otlp_traces_endpoint(),
            "https://trace-otlp.intake.datadoghq.com/api/v0.2/traces"
        );
        assert_eq!(
            DatadogSite::Eu1.otlp_traces_endpoint(),
            "https://trace-otlp.intake.datadoghq.eu/api/v0.2/traces"
        );
        assert_eq!(
            DatadogSite::Us1.otlp_metrics_endpoint(),
            "https://api.datadoghq.com/api/v2/otlp/v1/metrics"
        );
        assert_eq!(
            DatadogSite::Us1.otlp_logs_endpoint(),
            "https://http-intake.logs.datadoghq.com/api/v2/otlp/v1/logs"
        );
    }

    #[test]
    fn parse_datadog_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog:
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
