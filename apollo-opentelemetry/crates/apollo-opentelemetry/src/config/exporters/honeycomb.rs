//! Honeycomb OTLP exporter configuration.
//!
//! See [Honeycomb OpenTelemetry](https://docs.honeycomb.io/send-data/opentelemetry/)
//! for details.

use apollo_configuration::configuration;
use apollo_redaction::Redacted;

use super::otlp::{Compression, TlsConfig};

/// Honeycomb HTTP exporter configuration.
///
/// Endpoints by region:
/// - US: `api.honeycomb.io:443`
/// - EU: `api.eu1.honeycomb.io:443`
#[configuration]
pub(crate) struct HoneycombHttpExporterConfig {
    /// Honeycomb API key.
    #[config(required)]
    pub(crate) api_key: Redacted<String>,

    /// Honeycomb region.
    pub(crate) region: HoneycombRegion,

    /// Dataset name (required for Honeycomb Classic).
    pub(crate) dataset: Option<String>,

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

/// Honeycomb gRPC exporter configuration.
///
/// Endpoints by region:
/// - US: `api.honeycomb.io:443`
/// - EU: `api.eu1.honeycomb.io:443`
#[configuration]
pub(crate) struct HoneycombGrpcExporterConfig {
    /// Honeycomb API key.
    #[config(required)]
    pub(crate) api_key: Redacted<String>,

    /// Honeycomb region.
    pub(crate) region: HoneycombRegion,

    /// Dataset name (required for Honeycomb Classic).
    pub(crate) dataset: Option<String>,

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

/// Honeycomb region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum HoneycombRegion {
    /// US instance (api.honeycomb.io).
    #[config(default)]
    Us,
    /// EU instance (api.eu1.honeycomb.io).
    Eu,
}

impl HoneycombRegion {
    /// Returns the base HTTP endpoint for this region.
    ///
    /// See [Honeycomb endpoints](https://docs.honeycomb.io/get-started/configure/environments/send-data/#endpoints).
    fn base_endpoint(&self) -> &'static str {
        match self {
            Self::Us => "https://api.honeycomb.io",
            Self::Eu => "https://api.eu1.honeycomb.io",
        }
    }

    /// Returns the traces endpoint for this region.
    pub(crate) fn traces_endpoint(&self) -> String {
        format!("{}/v1/traces", self.base_endpoint())
    }

    /// Returns the logs endpoint for this region.
    pub(crate) fn logs_endpoint(&self) -> String {
        format!("{}/v1/logs", self.base_endpoint())
    }

    /// Returns the metrics endpoint for this region.
    pub(crate) fn metrics_endpoint(&self) -> String {
        format!("{}/v1/metrics", self.base_endpoint())
    }

    /// Returns the gRPC endpoint for this region.
    pub(crate) fn grpc_endpoint(&self) -> &'static str {
        match self {
            Self::Us => "https://api.honeycomb.io:443",
            Self::Eu => "https://api.eu1.honeycomb.io:443",
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;
    use crate::config::OpenTelemetryConfig;

    #[test]
    fn endpoint_generation() {
        // These endpoints are dynamically generated from base_endpoint()
        assert_eq!(
            HoneycombRegion::Us.traces_endpoint(),
            "https://api.honeycomb.io/v1/traces"
        );
        assert_eq!(
            HoneycombRegion::Eu.traces_endpoint(),
            "https://api.eu1.honeycomb.io/v1/traces"
        );
        assert_eq!(
            HoneycombRegion::Us.logs_endpoint(),
            "https://api.honeycomb.io/v1/logs"
        );
        assert_eq!(
            HoneycombRegion::Us.metrics_endpoint(),
            "https://api.honeycomb.io/v1/metrics"
        );
    }

    #[test]
    fn parse_honeycomb_http_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          honeycomb_http:
                            api_key: test-api-key
                            region: eu
                            dataset: my-dataset
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert!(!provider.processors.is_empty());
    }
}
