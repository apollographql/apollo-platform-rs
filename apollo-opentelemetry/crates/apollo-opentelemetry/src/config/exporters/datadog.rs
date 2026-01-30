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
    #[config(default)]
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
