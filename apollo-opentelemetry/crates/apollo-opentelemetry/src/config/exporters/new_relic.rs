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
    #[config(default)]
    pub(crate) region: NewRelicRegion,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the region-based endpoint.
    pub(crate) endpoint: Option<String>,

    /// Compression algorithm.
    #[config(default)]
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
    #[config(default)]
    pub(crate) region: NewRelicRegion,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the region-based endpoint.
    pub(crate) endpoint: Option<String>,

    /// Compression algorithm.
    #[config(default)]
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
