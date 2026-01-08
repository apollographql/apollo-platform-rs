//! OTLP exporter configuration.

use apollo_configuration::configuration;

use super::super::headers::HeaderMap;

/// OTLP HTTP exporter configuration.
#[configuration]
pub struct OtlpHttpExporterConfig {
    /// OTLP HTTP endpoint URL.
    ///
    /// Defaults to "http://localhost:4318" if not specified.
    pub endpoint: Option<String>,

    /// Additional HTTP headers (e.g., for authentication).
    pub headers: HeaderMap,

    /// Compression algorithm.
    pub compression: Option<Compression>,
}

/// OTLP gRPC exporter configuration.
#[configuration]
pub struct OtlpGrpcExporterConfig {
    /// OTLP gRPC endpoint URL.
    ///
    /// Defaults to "http://localhost:4317" if not specified.
    pub endpoint: Option<String>,

    /// Additional gRPC metadata headers (e.g., for authentication).
    pub headers: HeaderMap,

    /// Compression algorithm.
    pub compression: Option<Compression>,
}

/// Compression algorithm for OTLP transport.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum Compression {
    /// No compression.
    None,
    /// Gzip compression.
    Gzip,
}

/// OTLP transport protocol.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum Protocol {
    /// HTTP/protobuf transport (port 4318 by default).
    #[config(default)]
    Http,
    /// gRPC transport (port 4317 by default).
    Grpc,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_minimal() {
        let yaml = r#"{}"#;
        let config: OtlpHttpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.endpoint.is_none());
        assert!(config.headers.is_empty());
    }

    #[test]
    fn parses_http_full() {
        let yaml = r#"
endpoint: "https://otel-collector:4318"
headers:
  Authorization: "Bearer token123"
  X-Custom-Header: "custom-value"
compression: gzip
"#;
        let config: OtlpHttpExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.endpoint,
            Some("https://otel-collector:4318".to_string())
        );
        assert_eq!(config.headers.len(), 2);
        assert_eq!(config.compression, Some(Compression::Gzip));
    }

    #[test]
    fn parses_grpc_minimal() {
        let yaml = r#"{}"#;
        let config: OtlpGrpcExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.endpoint.is_none());
    }

    #[test]
    fn parses_grpc_full() {
        let yaml = r#"
endpoint: "https://otel-collector:4317"
headers:
  Authorization: "Bearer token123"
compression: gzip
"#;
        let config: OtlpGrpcExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            config.endpoint,
            Some("https://otel-collector:4317".to_string())
        );
        assert_eq!(config.compression, Some(Compression::Gzip));
    }
}
