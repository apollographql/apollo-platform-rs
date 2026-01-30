//! Grafana Cloud OTLP exporter configuration.
//!
//! See [Grafana Cloud OTLP](https://grafana.com/docs/grafana-cloud/send-data/otlp/)
//! for details.

use apollo_configuration::configuration;
use apollo_redaction::Redacted;

use super::otlp::{Compression, TlsConfig};

/// Grafana Cloud OTLP exporter configuration.
///
/// Uses Basic authentication with instance ID and API key.
/// Endpoint pattern: `https://otlp-gateway-{zone}.grafana.net/otlp`
#[configuration]
pub(crate) struct GrafanaCloudExporterConfig {
    /// Grafana Cloud instance ID.
    #[config(required)]
    pub(crate) instance_id: String,

    /// Grafana Cloud API key (typically starts with `glc_...`).
    #[config(required)]
    pub(crate) api_key: Redacted<String>,

    /// Grafana Cloud zone (e.g., `prod-us-central-0`).
    #[config(required)]
    pub(crate) zone: String,

    /// Custom endpoint URL override (e.g., for proxies).
    ///
    /// When set, overrides the zone-based endpoint.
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
