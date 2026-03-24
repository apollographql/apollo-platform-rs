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

    /// Headers as a comma-separated list of `name=value` pairs, with values percent-encoded.
    ///
    /// Example: `"api-key=abc123,x-tenant=my-org"`.
    /// Merged with `headers`; `headers_list` entries are appended after `headers` entries.
    pub(crate) headers_list: Option<String>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,

    /// Temporality preference for metric exports.
    ///
    /// Controls whether metrics are reported as cumulative totals or delta changes.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    ///
    /// Default: `cumulative`. See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference).
    pub(crate) temporality_preference: TemporalityPreference,

    /// Default histogram aggregation for metric exports.
    ///
    /// Controls the aggregation used for histogram instruments when no explicit view is configured.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    ///
    /// Default: `explicit_bucket_histogram`. See [`ExporterDefaultHistogramAggregation`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exporterdefaulthistogramaggregation).
    pub(crate) default_histogram_aggregation: DefaultHistogramAggregation,
}

/// OTLP gRPC exporter configuration.
///
/// Exports telemetry data over gRPC using the OTLP protocol.
/// See [`OtlpGrpcExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlpgrpcexporter)
/// and [`OtlpGrpcMetricExporter`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlpgrpcmetricexporter)
/// in the declarative configuration schema.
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

    /// Headers as a comma-separated list of `name=value` pairs, with values percent-encoded.
    ///
    /// Example: `"api-key=abc123,x-tenant=my-org"`.
    /// Merged with `headers`; `headers_list` entries are appended after `headers` entries.
    pub(crate) headers_list: Option<String>,

    /// TLS configuration.
    pub(crate) tls: Option<TlsConfig>,

    /// Temporality preference for metric exports.
    ///
    /// Controls whether metrics are reported as cumulative totals or delta changes.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    ///
    /// Default: `cumulative`. See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference).
    pub(crate) temporality_preference: TemporalityPreference,

    /// Default histogram aggregation for metric exports.
    ///
    /// Controls the aggregation used for histogram instruments when no explicit view is configured.
    /// Only applies when used as a metric exporter. Ignored for trace and log exporters.
    ///
    /// Default: `explicit_bucket_histogram`. See [`ExporterDefaultHistogramAggregation`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exporterdefaulthistogramaggregation).
    pub(crate) default_histogram_aggregation: DefaultHistogramAggregation,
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

/// Temporality preference for OTLP metric exports.
///
/// See [`ExporterTemporalityPreference`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exportertemporalitypreference)
/// in the declarative configuration schema.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum TemporalityPreference {
    /// Report metrics as cumulative totals since the start of collection (default).
    #[config(default)]
    Cumulative,
    /// Report metrics as delta changes since the last export.
    Delta,
    /// Use low-memory temporality, optimized for stateless clients.
    LowMemory,
}

/// Default histogram aggregation for OTLP metric exports.
///
/// See [`ExporterDefaultHistogramAggregation`](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#exporterdefaulthistogramaggregation)
/// in the declarative configuration schema.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum DefaultHistogramAggregation {
    /// Explicit bucket histogram with predefined boundaries (default).
    #[config(default)]
    ExplicitBucketHistogram,
    /// Base2 exponential bucket histogram.
    Base2ExponentialBucketHistogram,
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

    fn parse_otlp_http(yaml: &str) -> OtlpHttpExporterConfig {
        let config: OpenTelemetryConfig = parse_yaml(
            &format!(
                "tracer_provider:\n  processors:\n    - batch:\n        exporter:\n          otlp_http:\n{yaml}"
            ),
            &Default::default(),
        )
        .unwrap();
        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::OtlpHttp(cfg) = &batch.exporter else {
            panic!("expected OtlpHttp exporter");
        };
        cfg.clone()
    }

    fn parse_otlp_grpc(yaml: &str) -> OtlpGrpcExporterConfig {
        let config: OpenTelemetryConfig = parse_yaml(
            &format!(
                "tracer_provider:\n  processors:\n    - batch:\n        exporter:\n          otlp_grpc:\n{yaml}"
            ),
            &Default::default(),
        )
        .unwrap();
        let SpanProcessor::Batch(batch) = &config.tracer_provider.processors[0] else {
            panic!("expected Batch processor");
        };
        let SpanExporter::OtlpGrpc(cfg) = &batch.exporter else {
            panic!("expected OtlpGrpc exporter");
        };
        cfg.clone()
    }

    #[test]
    fn otlp_http_defaults() {
        let cfg = parse_otlp_http("            {}");
        assert_eq!(cfg.endpoint.as_str(), "http://localhost:4318/");
        assert_eq!(cfg.timeout, 10000);
        assert_eq!(cfg.encoding, OtlpEncoding::Protobuf);
        assert_eq!(cfg.compression, Compression::None);
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Cumulative);
        assert_eq!(
            cfg.default_histogram_aggregation,
            DefaultHistogramAggregation::ExplicitBucketHistogram
        );
        assert!(cfg.headers.is_empty());
        assert!(cfg.headers_list.is_none());
        assert!(cfg.tls.is_none());
    }

    #[test]
    fn otlp_grpc_defaults() {
        let cfg = parse_otlp_grpc("            {}");
        assert_eq!(cfg.endpoint.as_str(), "http://localhost:4317/");
        assert_eq!(cfg.timeout, 10000);
        assert_eq!(cfg.compression, Compression::None);
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Cumulative);
        assert_eq!(
            cfg.default_histogram_aggregation,
            DefaultHistogramAggregation::ExplicitBucketHistogram
        );
        assert!(cfg.headers.is_empty());
        assert!(cfg.headers_list.is_none());
        assert!(cfg.tls.is_none());
    }

    #[test]
    fn otlp_http_temporality_preference_all_variants() {
        let cfg = parse_otlp_http("            temporality_preference: cumulative");
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Cumulative);

        let cfg = parse_otlp_http("            temporality_preference: delta");
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Delta);

        let cfg = parse_otlp_http("            temporality_preference: low_memory");
        assert_eq!(cfg.temporality_preference, TemporalityPreference::LowMemory);
    }

    #[test]
    fn otlp_http_default_histogram_aggregation_all_variants() {
        let cfg =
            parse_otlp_http("            default_histogram_aggregation: explicit_bucket_histogram");
        assert_eq!(
            cfg.default_histogram_aggregation,
            DefaultHistogramAggregation::ExplicitBucketHistogram
        );

        let cfg = parse_otlp_http(
            "            default_histogram_aggregation: base2_exponential_bucket_histogram",
        );
        assert_eq!(
            cfg.default_histogram_aggregation,
            DefaultHistogramAggregation::Base2ExponentialBucketHistogram
        );
    }

    #[test]
    fn otlp_http_headers_list_stored() {
        let cfg = parse_otlp_http("            headers_list: \"api-key=abc123,x-tenant=my-org\"");
        assert_eq!(
            cfg.headers_list.as_deref(),
            Some("api-key=abc123,x-tenant=my-org")
        );
    }

    #[test]
    fn otlp_grpc_temporality_preference_delta() {
        let cfg = parse_otlp_grpc("            temporality_preference: delta");
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Delta);
    }
}
