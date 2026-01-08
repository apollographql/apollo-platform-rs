//! GCP telemetry exporter configuration.
//!
//! Supports exporting to Google Cloud Trace via OTLP.
//!
//! GCP's Telemetry API (`telemetry.googleapis.com`) accepts OTLP/gRPC traces.
//! Authentication is typically handled via Application Default Credentials (ADC),
//! but you can also provide an access token directly.

use apollo_configuration::configuration;

use super::super::RedactedApiKey;
use super::super::headers::HeaderMap;
use super::otlp::OtlpGrpcExporterConfig;

/// Default GCP Telemetry API endpoint for traces.
const DEFAULT_GCP_TRACE_ENDPOINT: &str = "https://telemetry.googleapis.com:443";

/// GCP exporter configuration.
///
/// Configures export to Google Cloud Platform observability services via OTLP.
/// GCP's Telemetry API only accepts traces (not logs or metrics) via OTLP.
#[configuration]
pub struct GcpExporterConfig {
    /// GCP project ID (required).
    ///
    /// Used to set the `x-goog-user-project` header for quota attribution.
    #[config(required)]
    pub project_id: String,

    /// OAuth2 access token for authentication.
    ///
    /// If not specified, you must configure Application Default Credentials (ADC)
    /// via the GOOGLE_APPLICATION_CREDENTIALS environment variable or metadata service.
    ///
    /// You can obtain a token using: `gcloud auth print-access-token`
    #[config(skip_validate)]
    pub access_token: Option<RedactedApiKey>,

    /// Custom Cloud Trace endpoint URL (overrides default).
    ///
    /// Defaults to `https://telemetry.googleapis.com:443`.
    pub endpoint: Option<String>,
}

impl GcpExporterConfig {
    /// Returns the effective endpoint URL.
    pub fn effective_endpoint(&self) -> &str {
        self.endpoint
            .as_deref()
            .unwrap_or(DEFAULT_GCP_TRACE_ENDPOINT)
    }
}

/// Convert GCP config to OTLP gRPC config.
///
/// GCP's Telemetry API only supports gRPC transport.
impl From<&GcpExporterConfig> for OtlpGrpcExporterConfig {
    fn from(config: &GcpExporterConfig) -> Self {
        let mut headers = HeaderMap::new();

        // Set project ID for quota attribution
        headers.insert("x-goog-user-project".to_string(), config.project_id.clone());

        // Set access token if provided
        if let Some(token) = &config.access_token {
            headers.insert(
                "authorization".to_string(),
                format!("Bearer {}", token.unredact()),
            );
        }

        Self {
            endpoint: Some(config.effective_endpoint().to_string()),
            headers,
            compression: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal() {
        let yaml = r#"
project_id: my-gcp-project
"#;
        let config: GcpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.project_id, "my-gcp-project");
        assert!(config.access_token.is_none());
        assert_eq!(
            config.effective_endpoint(),
            "https://telemetry.googleapis.com:443"
        );
    }

    #[test]
    fn parses_with_token() {
        let yaml = r#"
project_id: my-gcp-project
access_token: "ya29.access-token-here"
"#;
        let config: GcpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.project_id, "my-gcp-project");
        assert!(config.access_token.is_some());
    }

    #[test]
    fn parses_custom_endpoint() {
        let yaml = r#"
project_id: my-gcp-project
endpoint: "https://custom-telemetry.example.com:443"
"#;
        let config: GcpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "https://custom-telemetry.example.com:443"
        );
    }

    #[test]
    fn converts_to_otlp_grpc() {
        let yaml = r#"
project_id: my-gcp-project
access_token: "ya29.test-token"
"#;
        let config: GcpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        let otlp: OtlpGrpcExporterConfig = (&config).into();

        assert_eq!(
            otlp.endpoint,
            Some("https://telemetry.googleapis.com:443".to_string())
        );
        assert!(otlp.headers.contains_key("x-goog-user-project"));
        assert!(otlp.headers.contains_key("authorization"));
    }
}
