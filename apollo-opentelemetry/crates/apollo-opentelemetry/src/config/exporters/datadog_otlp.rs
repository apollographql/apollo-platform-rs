//! Datadog OTLP exporter configuration.
//!
//! See [Datadog OTLP Intake](https://docs.datadoghq.com/opentelemetry/setup/otlp_ingest/)
//! for endpoint URLs and authentication requirements.

use apollo_configuration::configuration;
use apollo_configuration::types::{HeaderValue, MetadataValue, Url};
use apollo_redaction::Redacted;

use super::otlp::{Compression, TlsConfig};

/// Datadog OTLP HTTP exporter configuration.
///
/// Sends telemetry to Datadog's OTLP intake over HTTP. For cloud endpoints, set `api_key` to
/// your Datadog API key. Omit `api_key` when sending to a local Datadog agent's OTLP receiver.
#[configuration]
pub(crate) struct DatadogOtlpHttpConfig {
    /// Datadog API key.
    ///
    /// Required for cloud intake endpoints. Omit when targeting a local agent.
    ///
    /// Setting a key marks the endpoint as Datadog's cloud intake, which receives only the traces
    /// the configured sampler keeps. Without one the endpoint is treated as a local agent, which
    /// receives every trace, tagged with its sampling priority, so it can compute APM metrics.
    pub(crate) api_key: Option<Redacted<HeaderValue>>,

    /// Datadog OTLP intake endpoint URL.
    ///
    /// Use the local agent's OTLP receiver, or the cloud intake endpoint for your Datadog site.
    /// See [Sending traces without an Agent](https://docs.datadoghq.com/opentelemetry/setup/agentless/traces/).
    #[config(required)]
    pub(crate) endpoint: Url,

    /// Compression algorithm.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

/// Datadog OTLP gRPC exporter configuration.
///
/// Sends telemetry to Datadog's OTLP intake over gRPC. For cloud endpoints, set `api_key` to
/// your Datadog API key. Omit `api_key` when sending to a local Datadog agent's OTLP receiver.
#[configuration]
pub(crate) struct DatadogOtlpGrpcConfig {
    /// Datadog API key.
    ///
    /// Required for cloud intake endpoints. Omit when targeting a local agent.
    ///
    /// Setting a key marks the endpoint as Datadog's cloud intake, which receives only the traces
    /// the configured sampler keeps. Without one the endpoint is treated as a local agent, which
    /// receives every trace, tagged with its sampling priority, so it can compute APM metrics.
    pub(crate) api_key: Option<Redacted<MetadataValue>>,

    /// Datadog OTLP intake endpoint URL.
    ///
    /// Use the local agent's OTLP receiver, or the cloud intake endpoint for your Datadog site.
    /// See [Sending traces without an Agent](https://docs.datadoghq.com/opentelemetry/setup/agentless/traces/).
    #[config(required)]
    pub(crate) endpoint: Url,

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
    use apollo_configuration::ConfigParser;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_datadog_otlp_http_exporter() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.eu/api/v0.2/traces
            "})
            .unwrap();

        assert!(!config.tracer_provider.processors.is_empty());
    }

    #[test]
    fn parse_datadog_otlp_http_exporter_no_api_key() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            endpoint: http://localhost:4318
            "})
            .unwrap();

        assert!(!config.tracer_provider.processors.is_empty());
    }

    #[test]
    fn parse_datadog_otlp_grpc_exporter() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_grpc:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.eu:4317
            "})
            .unwrap();

        assert!(!config.tracer_provider.processors.is_empty());
    }
}
