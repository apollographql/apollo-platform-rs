//! Datadog exporter configuration.

use apollo_configuration::configuration;

use super::super::RedactedApiKey;
use super::super::headers::HeaderMap;
use super::otlp::{Compression, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, Protocol};

/// Datadog site/region.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum DatadogSite {
    /// US1 - datadoghq.com (default).
    #[config(default)]
    Us1,
    /// US3 - us3.datadoghq.com.
    Us3,
    /// US5 - us5.datadoghq.com.
    Us5,
    /// EU - datadoghq.eu.
    Eu,
    /// AP1 - ap1.datadoghq.com (Asia-Pacific).
    Ap1,
}

impl DatadogSite {
    /// Returns the API hostname for this site.
    pub fn api_host(&self) -> &'static str {
        match self {
            Self::Us1 => "api.datadoghq.com",
            Self::Us3 => "api.us3.datadoghq.com",
            Self::Us5 => "api.us5.datadoghq.com",
            Self::Eu => "api.datadoghq.eu",
            Self::Ap1 => "api.ap1.datadoghq.com",
        }
    }

    /// Returns the OTLP endpoint URL for this site.
    pub fn otlp_endpoint(&self) -> String {
        format!("https://{}/api/v2/otlp", self.api_host())
    }
}

/// Datadog native exporter configuration.
///
/// Uses the native Datadog protocol to export telemetry data to a Datadog Agent.
#[configuration]
pub struct DatadogNativeExporterConfig {
    /// Datadog Agent endpoint.
    ///
    /// Defaults to "http://localhost:8126" if not specified.
    pub agent_endpoint: Option<String>,

    /// Whether to delegate sampling decisions to the Datadog Agent.
    ///
    /// When true (default), the agent will make sampling decisions.
    /// When false, sampling is controlled by the tracer_provider.sampler config.
    #[config(default = true)]
    pub agent_sampling: bool,

    /// Span types to mark as measured for APM analytics.
    pub measured_spans: Vec<String>,
}

/// Datadog OTLP exporter configuration.
///
/// Uses OTLP protocol to export telemetry data directly to Datadog's API.
#[configuration]
pub struct DatadogOtlpExporterConfig {
    /// Datadog site/region.
    pub site: DatadogSite,

    /// Custom OTLP endpoint URL (overrides site).
    pub endpoint: Option<String>,

    /// Datadog API key (required for direct API ingestion).
    #[config(required, skip_validate)]
    pub api_key: RedactedApiKey,

    /// Whether to delegate sampling decisions to the Datadog Agent.
    ///
    /// When true (default), the agent will make sampling decisions.
    /// When false, sampling is controlled by the tracer_provider.sampler config.
    #[config(default = true)]
    pub agent_sampling: bool,

    /// Span types to mark as measured for APM analytics.
    pub measured_spans: Vec<String>,

    /// OTLP transport protocol.
    pub protocol: Protocol,
}

impl DatadogOtlpExporterConfig {
    /// Returns the effective OTLP endpoint URL.
    pub fn effective_endpoint(&self) -> String {
        self.endpoint
            .clone()
            .unwrap_or_else(|| self.site.otlp_endpoint())
    }
}

impl DatadogOtlpExporterConfig {
    /// Build headers for Datadog authentication.
    fn build_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("DD-API-KEY".to_string(), self.api_key.unredact().clone());
        headers
    }
}

/// Convert Datadog OTLP config to generic OTLP HTTP config.
impl From<&DatadogOtlpExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &DatadogOtlpExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

/// Convert Datadog OTLP config to generic OTLP gRPC config.
impl From<&DatadogOtlpExporterConfig> for OtlpGrpcExporterConfig {
    fn from(config: &DatadogOtlpExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint()),
            headers: config.build_headers(),
            compression: Some(Compression::Gzip),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datadog_native_parses_minimal() {
        let yaml = r#"{}"#;
        let config: DatadogNativeExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.agent_endpoint.is_none());
        assert!(config.agent_sampling);
        assert!(config.measured_spans.is_empty());
    }

    #[test]
    fn datadog_native_parses_full() {
        let yaml = r#"
agent_endpoint: "http://datadog-agent:8126"
agent_sampling: false
measured_spans:
  - "http.request"
  - "graphql.execute"
"#;
        let config: DatadogNativeExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.agent_endpoint,
            Some("http://datadog-agent:8126".to_string())
        );
        assert!(!config.agent_sampling);
        assert_eq!(config.measured_spans.len(), 2);
    }

    #[test]
    fn datadog_otlp_parses_minimal() {
        let yaml = r#"
api_key: "dd-api-key-minimal"
"#;
        let config: DatadogOtlpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://api.datadoghq.com/api/v2/otlp"
        );
    }

    #[test]
    fn datadog_otlp_parses_eu_site() {
        let yaml = r#"
site: eu
api_key: "dd-api-key-eu"
"#;
        let config: DatadogOtlpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://api.datadoghq.eu/api/v2/otlp"
        );
    }

    #[test]
    fn datadog_otlp_parses_custom_endpoint() {
        let yaml = r#"
site: us1
api_key: "dd-api-key-custom"
endpoint: "https://custom-dd-proxy.example.com/otlp"
"#;
        let config: DatadogOtlpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://custom-dd-proxy.example.com/otlp"
        );
    }
}
