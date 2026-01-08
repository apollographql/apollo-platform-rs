//! New Relic exporter configuration.

use apollo_configuration::configuration;

use super::super::RedactedApiKey;
use super::super::headers::HeaderMap;
use super::otlp::{Compression, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, Protocol};

/// New Relic region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum NewRelicRegion {
    /// United States (otlp.nr-data.net).
    #[config(default)]
    Us,
    /// European Union (otlp.eu01.nr-data.net).
    Eu,
}

impl NewRelicRegion {
    /// Returns the OTLP endpoint URL for this region.
    pub fn endpoint_url(&self) -> &'static str {
        match self {
            Self::Us => "https://otlp.nr-data.net",
            Self::Eu => "https://otlp.eu01.nr-data.net",
        }
    }
}

/// New Relic exporter configuration.
#[configuration]
pub struct NewRelicExporterConfig {
    /// New Relic region.
    pub region: NewRelicRegion,

    /// Custom OTLP endpoint URL (overrides region).
    pub endpoint: Option<String>,

    /// New Relic API key (required for authentication).
    #[config(required, skip_validate)]
    pub api_key: RedactedApiKey,

    /// OTLP transport protocol.
    pub protocol: Protocol,
}

impl NewRelicExporterConfig {
    /// Returns the effective OTLP endpoint URL.
    pub fn effective_endpoint(&self) -> &str {
        self.endpoint
            .as_deref()
            .unwrap_or_else(|| self.region.endpoint_url())
    }
}

impl NewRelicExporterConfig {
    /// Build headers for New Relic authentication.
    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("api-key".to_string(), self.api_key.unredact().clone());
        headers
    }
}

/// Convert New Relic config to OTLP HTTP config.
impl From<&NewRelicExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &NewRelicExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint().to_string()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

/// Convert New Relic config to OTLP gRPC config.
impl From<&NewRelicExporterConfig> for OtlpGrpcExporterConfig {
    fn from(config: &NewRelicExporterConfig) -> Self {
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
api_key: "NRAK-MINIMALKEY"
"#;
        let config: NewRelicExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.effective_endpoint(), "https://otlp.nr-data.net");
    }

    #[test]
    fn parses_eu_region() {
        let yaml = r#"
api_key: "NRAK-EUKEY"
region: eu
"#;
        let config: NewRelicExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.effective_endpoint(), "https://otlp.eu01.nr-data.net");
    }

    #[test]
    fn parses_custom_endpoint() {
        let yaml = r#"
region: us
endpoint: "https://custom-nr-proxy.example.com"
api_key: "NRAK-CUSTOM"
"#;
        let config: NewRelicExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://custom-nr-proxy.example.com"
        );
    }
}
