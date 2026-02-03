//! New Relic OTLP exporter configuration.
//!
//! See [New Relic OTLP](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/)
//! for details.

use apollo_configuration::configuration;
use apollo_redaction::Redacted;

use super::otlp::{Compression, TlsConfig};

/// New Relic HTTP exporter configuration.
///
/// Endpoints by region:
/// - US: `otlp.nr-data.net:4318`
/// - EU: `otlp.eu01.nr-data.net:4318`
/// - FedRAMP: `gov-otlp.nr-data.net:4318`
#[configuration]
pub(crate) struct NewRelicHttpExporterConfig {
    /// New Relic license key (Ingest type).
    #[config(required)]
    pub(crate) license_key: Redacted<String>,

    /// New Relic region.
    pub(crate) region: NewRelicRegion,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the region-based endpoint.
    pub(crate) endpoint: Option<String>,

    /// Compression algorithm.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

/// New Relic gRPC exporter configuration.
///
/// Endpoints by region:
/// - US: `otlp.nr-data.net:4317`
/// - EU: `otlp.eu01.nr-data.net:4317`
/// - FedRAMP: `gov-otlp.nr-data.net:4317`
#[configuration]
pub(crate) struct NewRelicGrpcExporterConfig {
    /// New Relic license key (Ingest type).
    #[config(required)]
    pub(crate) license_key: Redacted<String>,

    /// New Relic region.
    pub(crate) region: NewRelicRegion,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the region-based endpoint.
    pub(crate) endpoint: Option<String>,

    /// Compression algorithm.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

/// New Relic region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum NewRelicRegion {
    /// US datacenter (otlp.nr-data.net).
    #[config(default)]
    Us,
    /// EU datacenter (otlp.eu01.nr-data.net).
    Eu,
    /// US FedRAMP (gov-otlp.nr-data.net).
    Fedramp,
}

impl NewRelicRegion {
    /// Returns the base HTTP endpoint (without signal path) for this region.
    ///
    /// See [New Relic OTLP endpoints](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
    pub(crate) fn http_endpoint(&self) -> &'static str {
        match self {
            Self::Us => "https://otlp.nr-data.net:4318",
            Self::Eu => "https://otlp.eu01.nr-data.net:4318",
            Self::Fedramp => "https://gov-otlp.nr-data.net:4318",
        }
    }

    /// Returns the gRPC endpoint for this region.
    ///
    /// See [New Relic OTLP endpoints](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
    pub(crate) fn grpc_endpoint(&self) -> &'static str {
        match self {
            Self::Us => "https://otlp.nr-data.net:4317",
            Self::Eu => "https://otlp.eu01.nr-data.net:4317",
            Self::Fedramp => "https://gov-otlp.nr-data.net:4317",
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_new_relic_http_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            region: eu
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert!(!provider.processors.is_empty());
    }
}
