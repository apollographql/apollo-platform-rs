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
    #[config(default)]
    pub(crate) region: HoneycombRegion,

    /// Dataset name (required for Honeycomb Classic).
    pub(crate) dataset: Option<String>,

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
    #[config(default)]
    pub(crate) region: HoneycombRegion,

    /// Dataset name (required for Honeycomb Classic).
    pub(crate) dataset: Option<String>,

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
