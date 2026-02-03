//! OTLP exporter configuration.
//!
//! See the [OTLP Exporter specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/)
//! for details on configuration options and defaults.

use apollo_configuration::configuration;
use apollo_configuration::types::HeaderName;
use apollo_configuration::types::HeaderValue;
use apollo_redaction::Redacted;

/// OTLP HTTP exporter configuration.
///
/// Exports telemetry data over HTTP using the OTLP protocol.
/// See the [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/)
/// for details.
#[configuration]
pub(crate) struct OtlpHttpExporterConfig {
    /// Endpoint URL. Signal-specific paths are appended automatically.
    ///
    /// Default: `http://localhost:4318` per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    /// Signal paths (`/v1/traces`, `/v1/metrics`, `/v1/logs`) are appended.
    #[config(default = "http://localhost:4318".to_string())]
    pub(crate) endpoint: String,

    /// Message encoding format.
    ///
    /// Default: `protobuf` per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    pub(crate) encoding: OtlpEncoding,

    /// Compression algorithm.
    ///
    /// Default: no compression per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    ///
    /// Default: 10000ms per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// Custom headers as key-value pairs.
    pub(crate) headers: Vec<Header>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

/// OTLP gRPC exporter configuration.
///
/// Exports telemetry data over gRPC using the OTLP protocol.
/// See the [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/)
/// for details.
#[configuration]
pub(crate) struct OtlpGrpcExporterConfig {
    /// Server address.
    ///
    /// Default: `http://localhost:4317` per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    #[config(default = "http://localhost:4317".to_string())]
    pub(crate) endpoint: String,

    /// Compression algorithm.
    ///
    /// Default: no compression per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    ///
    /// Default: 10000ms per [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/).
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// Custom headers as key-value pairs.
    pub(crate) headers: Vec<Header>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,
}

/// OTLP message encoding format.
///
/// See the [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/)
/// for details on encoding options.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum OtlpEncoding {
    /// Protocol Buffers encoding (default, most efficient).
    #[config(default)]
    Protobuf,
    /// JSON encoding (may not be supported by all implementations).
    Json,
}

/// Compression algorithm for OTLP exports.
///
/// See the [OTLP specification](https://opentelemetry.io/docs/specs/otel/protocol/exporter/)
/// for details.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum Compression {
    /// No compression (default).
    #[config(default)]
    None,
    /// Gzip compression.
    Gzip,
}

/// Custom header key-value pair.
#[configuration]
pub(crate) struct Header {
    /// Header name.
    #[config(required)]
    pub(crate) name: HeaderName,

    /// Header value (may contain sensitive data like API keys).
    #[config(required)]
    pub(crate) value: Redacted<HeaderValue>,
}

/// TLS configuration for OTLP connections.
#[configuration]
pub(crate) struct TlsConfig {
    /// Path to CA certificate file.
    pub(crate) ca_file: Option<String>,

    /// Path to client certificate file.
    pub(crate) cert_file: Option<String>,

    /// Path to client private key file.
    pub(crate) key_file: Option<String>,

    /// Skip server certificate verification (insecure, use only for testing).
    #[config(default = false)]
    pub(crate) insecure: bool,

    /// Skip hostname verification (insecure, use only for testing).
    #[config(default = false)]
    pub(crate) insecure_skip_verify: bool,
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_otlp_http_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318/v1/traces
                            encoding: protobuf
                            compression: gzip
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert_eq!(provider.processors.len(), 1);
    }

    #[test]
    fn parse_otlp_grpc_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_grpc:
                            endpoint: http://localhost:4317
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert!(!provider.processors.is_empty());
    }
}
