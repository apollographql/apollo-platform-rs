//! AWS telemetry exporter configuration.
//!
//! Supports exporting to AWS CloudWatch via OTLP:
//! - Traces: `https://xray.{region}.amazonaws.com/v1/traces`
//! - Logs: `https://logs.{region}.amazonaws.com/v1/logs`
//!
//! Authentication uses AWS SigV4 signing, which requires AWS credentials to be configured
//! via environment variables (AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY) or IAM roles.
//!
//! Note: There is no direct OTLP endpoint for CloudWatch Metrics. For metrics, use an
//! OTel Collector with the AWS CloudWatch exporter.

use apollo_configuration::configuration;

use super::super::headers::HeaderMap;
use super::otlp::OtlpHttpExporterConfig;

/// AWS X-Ray exporter configuration for traces.
///
/// Configures export to AWS X-Ray via OTLP.
///
/// Note: AWS X-Ray OTLP endpoint requires SigV4 authentication. You must configure
/// AWS credentials via environment variables or IAM roles. For simpler setup,
/// consider using an OTel Collector with the AWS X-Ray exporter.
#[configuration]
pub struct AwsExporterConfig {
    /// AWS region (e.g., us-east-1, eu-west-1).
    #[config(default = "us-east-1".to_string())]
    pub region: String,

    /// Custom X-Ray OTLP endpoint URL (overrides default).
    ///
    /// Defaults to `https://xray.{region}.amazonaws.com/v1/traces`.
    pub endpoint: Option<String>,
}

impl AwsExporterConfig {
    /// Returns the effective X-Ray OTLP endpoint URL.
    pub fn effective_endpoint(&self) -> String {
        self.endpoint
            .clone()
            .unwrap_or_else(|| format!("https://xray.{}.amazonaws.com/v1/traces", self.region))
    }
}

/// Convert AWS traces config to OTLP HTTP config.
///
/// Note: This sets up the endpoint but does NOT handle SigV4 authentication.
/// AWS credentials must be configured separately via environment variables
/// or by using an OTel Collector that handles AWS authentication.
impl From<&AwsExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &AwsExporterConfig) -> Self {
        Self {
            endpoint: Some(config.effective_endpoint()),
            headers: HeaderMap::new(),
            compression: None,
        }
    }
}

/// AWS CloudWatch Logs exporter configuration.
///
/// Configures export to AWS CloudWatch Logs via OTLP.
///
/// Note: AWS CloudWatch Logs OTLP endpoint requires SigV4 authentication. You must configure
/// AWS credentials via environment variables or IAM roles. For simpler setup,
/// consider using an OTel Collector with the AWS CloudWatch exporter.
#[configuration]
pub struct AwsLogsExporterConfig {
    /// AWS region (e.g., us-east-1, eu-west-1).
    #[config(default = "us-east-1".to_string())]
    pub region: String,

    /// CloudWatch Log Group name (required).
    #[config(required)]
    pub log_group: String,

    /// CloudWatch Log Stream name (required).
    #[config(required)]
    pub log_stream: String,

    /// Custom CloudWatch Logs OTLP endpoint URL (overrides default).
    ///
    /// Defaults to `https://logs.{region}.amazonaws.com/v1/logs`.
    pub endpoint: Option<String>,
}

impl AwsLogsExporterConfig {
    /// Returns the effective CloudWatch Logs OTLP endpoint URL.
    pub fn effective_endpoint(&self) -> String {
        self.endpoint
            .clone()
            .unwrap_or_else(|| format!("https://logs.{}.amazonaws.com/v1/logs", self.region))
    }
}

/// Convert AWS logs config to OTLP HTTP config.
///
/// Sets up the endpoint and required headers for CloudWatch Logs.
///
/// Note: This does NOT handle SigV4 authentication. AWS credentials must be
/// configured separately via environment variables or IAM roles.
impl From<&AwsLogsExporterConfig> for OtlpHttpExporterConfig {
    fn from(config: &AwsLogsExporterConfig) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert("x-aws-log-group".to_string(), config.log_group.clone());
        headers.insert("x-aws-log-stream".to_string(), config.log_stream.clone());

        Self {
            endpoint: Some(config.effective_endpoint()),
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
        let yaml = r#"{}"#;
        let config: AwsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.region, "us-east-1");
        assert_eq!(
            config.effective_endpoint(),
            "https://xray.us-east-1.amazonaws.com/v1/traces"
        );
    }

    #[test]
    fn parses_eu_region() {
        let yaml = r#"
region: eu-west-1
"#;
        let config: AwsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.region, "eu-west-1");
        assert_eq!(
            config.effective_endpoint(),
            "https://xray.eu-west-1.amazonaws.com/v1/traces"
        );
    }

    #[test]
    fn parses_custom_endpoint() {
        let yaml = r#"
region: us-east-1
endpoint: "http://localhost:4318/v1/traces"
"#;
        let config: AwsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.effective_endpoint(),
            "http://localhost:4318/v1/traces"
        );
    }

    #[test]
    fn converts_to_otlp_http() {
        let yaml = r#"
region: us-west-2
"#;
        let config: AwsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        let otlp: OtlpHttpExporterConfig = (&config).into();

        assert_eq!(
            otlp.endpoint,
            Some("https://xray.us-west-2.amazonaws.com/v1/traces".to_string())
        );
    }

    #[test]
    fn logs_parses_minimal() {
        let yaml = r#"
log_group: "/aws/my-app"
log_stream: "my-stream"
"#;
        let config: AwsLogsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.region, "us-east-1");
        assert_eq!(config.log_group, "/aws/my-app");
        assert_eq!(config.log_stream, "my-stream");
        assert_eq!(
            config.effective_endpoint(),
            "https://logs.us-east-1.amazonaws.com/v1/logs"
        );
    }

    #[test]
    fn logs_parses_eu_region() {
        let yaml = r#"
region: eu-west-1
log_group: "/aws/my-app"
log_stream: "my-stream"
"#;
        let config: AwsLogsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.region, "eu-west-1");
        assert_eq!(
            config.effective_endpoint(),
            "https://logs.eu-west-1.amazonaws.com/v1/logs"
        );
    }

    #[test]
    fn logs_converts_to_otlp_http_with_headers() {
        let yaml = r#"
region: us-west-2
log_group: "/aws/my-app"
log_stream: "instance-1"
"#;
        let config: AwsLogsExporterConfig = serde_yaml::from_str(yaml).unwrap();
        let otlp: OtlpHttpExporterConfig = (&config).into();

        assert_eq!(
            otlp.endpoint,
            Some("https://logs.us-west-2.amazonaws.com/v1/logs".to_string())
        );
        assert!(otlp.headers.contains_key("x-aws-log-group"));
        assert!(otlp.headers.contains_key("x-aws-log-stream"));
    }
}
