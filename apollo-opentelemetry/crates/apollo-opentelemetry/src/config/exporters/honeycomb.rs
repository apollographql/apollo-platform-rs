//! Honeycomb exporter configuration.

use apollo_configuration::configuration;

use super::super::RedactedApiKey;
use super::super::headers::HeaderMap;
use super::otlp::{Compression, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, Protocol};

/// Honeycomb region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum HoneycombRegion {
    /// United States (api.honeycomb.io).
    #[config(default)]
    Us,
    /// European Union (api.eu1.honeycomb.io).
    Eu,
}

impl HoneycombRegion {
    /// Returns the API endpoint URL for this region.
    pub fn endpoint_url(&self) -> &'static str {
        match self {
            Self::Us => "https://api.honeycomb.io",
            Self::Eu => "https://api.eu1.honeycomb.io",
        }
    }
}

/// Honeycomb exporter configuration.
#[configuration]
pub struct HoneycombExporterConfig {
    /// Honeycomb region.
    pub region: HoneycombRegion,

    /// Custom API endpoint URL (overrides region).
    pub endpoint: Option<String>,

    /// Honeycomb API key (required for authentication).
    #[config(required, skip_validate)]
    pub api_key: RedactedApiKey,

    /// Dataset name (optional, uses environment if not specified).
    pub dataset: Option<String>,

    /// OTLP transport protocol.
    pub protocol: Protocol,
}

impl HoneycombExporterConfig {
    /// Returns the effective API endpoint URL.
    pub fn effective_endpoint(&self) -> &str {
        self.endpoint
            .as_deref()
            .unwrap_or_else(|| self.region.endpoint_url())
    }
}

impl HoneycombExporterConfig {
    /// Build headers for Honeycomb authentication.
    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();

        // Honeycomb uses x-honeycomb-team header for API key
        headers.insert(
            "x-honeycomb-team".to_string(),
            self.api_key.unredact().clone(),
        );

        // Optionally set dataset header
        if let Some(dataset) = &self.dataset {
            headers.insert("x-honeycomb-dataset".to_string(), dataset.clone());
        }

        headers
    }
}

/// Convert Honeycomb config to OTLP HTTP config.
impl From<&HoneycombExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &HoneycombExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint().to_string()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

/// Convert Honeycomb config to OTLP gRPC config.
impl From<&HoneycombExporterConfig> for OtlpGrpcExporterConfig {
    fn from(config: &HoneycombExporterConfig) -> Self {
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
api_key: "hcaik_minimal_key"
"#;
        let config: HoneycombExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.effective_endpoint(), "https://api.honeycomb.io");
    }

    #[test]
    fn parses_eu_region() {
        let yaml = r#"
region: eu
api_key: "hcaik_eu_key"
dataset: "eu-traces"
"#;
        let config: HoneycombExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.effective_endpoint(), "https://api.eu1.honeycomb.io");
    }

    #[test]
    fn parses_custom_endpoint() {
        let yaml = r#"
region: us
endpoint: "https://custom-honeycomb.example.com"
api_key: "hcaik_test"
dataset: "dev-traces"
"#;
        let config: HoneycombExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://custom-honeycomb.example.com"
        );
    }
}
