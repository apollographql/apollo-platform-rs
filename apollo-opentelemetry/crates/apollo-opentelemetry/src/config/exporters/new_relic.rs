//! New Relic OTLP exporter configuration.
//!
//! See [New Relic OTLP](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/)
//! for details.

use apollo_configuration::configuration;
use apollo_configuration::types::{HeaderValue, Url};
use apollo_redaction::Redacted;

use super::otlp::{Compression, TlsConfig};

/// New Relic HTTP exporter configuration.
#[configuration]
pub(crate) struct NewRelicHttpExporterConfig {
    /// New Relic license key (Ingest type).
    #[config(required)]
    pub(crate) license_key: Redacted<HeaderValue>,

    /// New Relic OTLP endpoint URL.
    ///
    /// See [New Relic OTLP endpoints](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#configure-endpoint-port-protocol)
    /// for endpoint URLs by region:
    /// - US: `https://otlp.nr-data.net:4318`
    /// - EU: `https://otlp.eu01.nr-data.net:4318`
    /// - FedRAMP: `https://gov-otlp.nr-data.net:4318`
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

/// New Relic gRPC exporter configuration.
#[configuration]
pub(crate) struct NewRelicGrpcExporterConfig {
    /// New Relic license key (Ingest type).
    #[config(required)]
    pub(crate) license_key: Redacted<HeaderValue>,

    /// New Relic OTLP endpoint URL.
    ///
    /// See [New Relic OTLP endpoints](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#configure-endpoint-port-protocol)
    /// for endpoint URLs by region:
    /// - US: `https://otlp.nr-data.net:4317`
    /// - EU: `https://otlp.eu01.nr-data.net:4317`
    /// - FedRAMP: `https://gov-otlp.nr-data.net:4317`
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
    fn parse_new_relic_http_exporter() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            endpoint: https://otlp.eu01.nr-data.net:4318
            "})
            .unwrap();

        assert!(!config.tracer_provider.processors.is_empty());
    }
}
