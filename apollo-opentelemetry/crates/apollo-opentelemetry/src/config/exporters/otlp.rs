//! OTLP exporter configuration.
//!
//! See the [OTel declarative configuration schema](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpexporter)
//! for the full field reference.

use apollo_configuration::configuration;
use apollo_configuration::types::{HeaderName, HeaderValue, Url};
use apollo_redaction::Redacted;

/// OTLP HTTP exporter configuration.
///
/// Exports telemetry data over HTTP using the OTLP protocol.
/// See [`OtlpHttpExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpexporter)
/// and [`OtlpHttpMetricExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpmetricexporter)
/// in the declarative configuration schema.
///
/// ## Unsupported fields
///
/// `default_histogram_aggregation` is not supported.
#[configuration]
pub(crate) struct OtlpHttpExporterConfig {
    /// Endpoint URL. Signal-specific paths are appended automatically.
    ///
    /// Default: `http://localhost:4318` — signal paths (`/v1/traces`, `/v1/metrics`, `/v1/logs`) are appended.
    #[config(default = "http://localhost:4318".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,

    /// Message encoding format.
    ///
    /// Default: `protobuf`.
    pub(crate) encoding: OtlpEncoding,

    /// Compression algorithm.
    ///
    /// Default: no compression.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    ///
    /// Default: 10000ms.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// Custom headers as key-value pairs.
    pub(crate) headers: Vec<Header>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,

    /// Temporality preference for metric exports.
    ///
    /// Controls whether metrics are reported as cumulative totals or delta changes.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    /// See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference).
    ///
    /// Default: `cumulative`.
    pub(crate) temporality_preference: TemporalityPreference,
}

/// OTLP gRPC exporter configuration.
///
/// Exports telemetry data over gRPC using the OTLP protocol.
/// See [`OtlpGrpcExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlpgrpcexporter)
/// and [`OtlpGrpcMetricExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlpgrpcmetricexporter)
/// in the declarative configuration schema.
///
/// ## Unsupported fields
///
/// `default_histogram_aggregation` is not supported.
#[configuration]
pub(crate) struct OtlpGrpcExporterConfig {
    /// Server address.
    ///
    /// Default: `http://localhost:4317`.
    #[config(default = "http://localhost:4317".parse::<url::Url>().unwrap().into())]
    pub(crate) endpoint: Url,

    /// Compression algorithm.
    ///
    /// Default: no compression.
    pub(crate) compression: Compression,

    /// Export timeout in milliseconds.
    ///
    /// Default: 10000ms.
    #[config(default = 10000)]
    pub(crate) timeout: u64,

    /// Custom headers as key-value pairs.
    pub(crate) headers: Vec<Header>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,

    /// Temporality preference for metric exports.
    ///
    /// Controls whether metrics are reported as cumulative totals or delta changes.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    /// See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference).
    ///
    /// Default: `cumulative`.
    pub(crate) temporality_preference: TemporalityPreference,
}

/// OTLP message encoding format.
///
/// See [`OtlpHttpEncoding`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpencoding)
/// in the declarative configuration schema.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum OtlpEncoding {
    /// Protocol Buffers encoding (default, most efficient).
    #[config(default)]
    Protobuf,
    /// JSON encoding (may not be supported by all implementations).
    Json,
}

/// Temporality preference for OTLP metric exports.
///
/// See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference)
/// in the declarative configuration schema.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum TemporalityPreference {
    /// Report metrics as cumulative totals since the start of collection.
    #[config(default)]
    Cumulative,
    /// Report metrics as delta changes since the last export.
    Delta,
    /// Use low-memory temporality, optimized for stateless clients.
    LowMemory,
}

/// Compression algorithm for OTLP exports.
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

    use super::*;
    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    #[test]
    fn otlp_http_defaults() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http: {}
            "},
            &Default::default(),
        )
        .unwrap();
        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::OtlpHttp(cfg) = &batch.exporter else {
            panic!("expected OtlpHttp exporter");
        };
        assert_eq!(cfg.endpoint.as_str(), "http://localhost:4318/");
        assert_eq!(cfg.timeout, 10000);
        assert_eq!(cfg.encoding, OtlpEncoding::Protobuf);
        assert_eq!(cfg.compression, Compression::None);
        assert_eq!(
            cfg.temporality_preference,
            TemporalityPreference::Cumulative
        );
        assert!(cfg.headers.is_empty());
        assert!(cfg.tls.is_none());
    }

    #[test]
    fn otlp_grpc_defaults() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_grpc: {}
            "},
            &Default::default(),
        )
        .unwrap();
        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::OtlpGrpc(cfg) = &batch.exporter else {
            panic!("expected OtlpGrpc exporter");
        };
        assert_eq!(cfg.endpoint.as_str(), "http://localhost:4317/");
        assert_eq!(cfg.timeout, 10000);
        assert_eq!(cfg.compression, Compression::None);
        assert_eq!(
            cfg.temporality_preference,
            TemporalityPreference::Cumulative
        );
        assert!(cfg.headers.is_empty());
        assert!(cfg.tls.is_none());
    }

    #[test]
    fn otlp_http_temporality_preference_all_variants() {
        for (yaml_value, expected) in [
            ("cumulative", TemporalityPreference::Cumulative),
            ("delta", TemporalityPreference::Delta),
            ("low_memory", TemporalityPreference::LowMemory),
        ] {
            let config: OpenTelemetryConfig = parse_yaml(
                &indoc::formatdoc! {"
                    tracer_provider:
                      processors:
                        - batch:
                            exporter:
                              otlp_http:
                                temporality_preference: {yaml_value}
                "},
                &Default::default(),
            )
            .unwrap();
            let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
                panic!("expected Batch processor");
            };
            let SpanExporter::OtlpHttp(cfg) = &batch.exporter else {
                panic!("expected OtlpHttp exporter");
            };
            assert_eq!(cfg.temporality_preference, expected);
        }
    }
}
