//! Grafana Cloud exporter configuration.

use apollo_configuration::configuration;
use base64::Engine;

use super::super::RedactedApiKey;
use super::super::headers::HeaderMap;
use super::otlp::{Compression, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, Protocol};

/// Grafana Cloud region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum GrafanaRegion {
    /// United States (us-central-0).
    #[config(default)]
    Us,
    /// European Union (eu-west-0).
    Eu,
}

impl GrafanaRegion {
    /// Returns the default OTLP endpoint URL for this region.
    pub fn endpoint_url(&self) -> &'static str {
        match self {
            Self::Us => "https://otlp-gateway-prod-us-central-0.grafana.net/otlp",
            Self::Eu => "https://otlp-gateway-prod-eu-west-0.grafana.net/otlp",
        }
    }
}

/// Grafana Cloud exporter configuration.
#[configuration]
pub struct GrafanaExporterConfig {
    /// Grafana Cloud region.
    pub region: GrafanaRegion,

    /// Custom OTLP endpoint URL (overrides region).
    pub endpoint: Option<String>,

    /// Grafana instance ID (required for authentication).
    #[config(required)]
    pub instance_id: String,

    /// Grafana API key (required for authentication).
    #[config(required, skip_validate)]
    pub api_key: RedactedApiKey,

    /// OTLP transport protocol.
    pub protocol: Protocol,
}

impl GrafanaExporterConfig {
    /// Returns the effective endpoint URL.
    pub fn effective_endpoint(&self) -> &str {
        self.endpoint
            .as_deref()
            .unwrap_or_else(|| self.region.endpoint_url())
    }
}

impl GrafanaExporterConfig {
    /// Build headers for Grafana authentication.
    ///
    /// Grafana Cloud uses Basic Auth with instance_id:api_key.
    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let credentials = format!("{}:{}", self.instance_id, self.api_key.unredact());
        let encoded = base64::engine::general_purpose::STANDARD.encode(credentials);
        headers.insert("Authorization".to_string(), format!("Basic {encoded}"));
        headers
    }
}

/// Convert Grafana config to OTLP HTTP config.
impl From<&GrafanaExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &GrafanaExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint().to_string()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

/// Convert Grafana config to OTLP gRPC config.
impl From<&GrafanaExporterConfig> for OtlpGrpcExporterConfig {
    fn from(config: &GrafanaExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint().to_string()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal() {
        let yaml = r#"
instance_id: "123456"
api_key: "glc_minimal_key"
"#;
        let config: GrafanaExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://otlp-gateway-prod-us-central-0.grafana.net/otlp"
        );
    }

    #[test]
    fn parses_eu_region() {
        let yaml = r#"
region: eu
instance_id: "789012"
api_key: "glc_eu_key"
"#;
        let config: GrafanaExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://otlp-gateway-prod-eu-west-0.grafana.net/otlp"
        );
    }

    #[test]
    fn parses_custom_endpoint() {
        let yaml = r#"
region: us
endpoint: "https://custom-grafana.example.com/otlp"
instance_id: "custom-instance"
api_key: "glc_custom_key"
"#;
        let config: GrafanaExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://custom-grafana.example.com/otlp"
        );
    }
}
