//! OTLP exporter configuration.
//!
//! See the [OTel declarative configuration schema](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpexporter)
//! for the full field reference.

use std::borrow::Cow;

use apollo_configuration::Validate;
use apollo_configuration::configuration;
use apollo_configuration::types::{HeaderName, HeaderValue, Url};
use apollo_redaction::Redacted;
use schemars::JsonSchema;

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
    /// Merged with `headers`; `headers` takes priority on duplicate keys.
    pub(crate) headers_list: Option<HeadersList>,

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
    /// Merged with `headers`; `headers` takes priority on duplicate keys.
    pub(crate) headers_list: Option<HeadersList>,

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

/// Headers as a comma-separated list of `name=value` pairs, with values percent-encoded.
///
/// Example: `"api-key=abc123,x-tenant=my%2Dorg"`.
///
/// `headers` takes priority over `headers_list` on duplicate keys.
#[derive(Debug, Clone, Default)]
pub(crate) struct HeadersList(String);

impl HeadersList {
    pub(crate) fn new(s: impl Into<String>) -> Self {
        HeadersList(s.into())
    }

    /// Returns an iterator over `(name, decoded_value)` pairs.
    ///
    /// Entries with a missing `=` or an empty name are skipped; they are also
    /// reported as validation errors when the config is parsed.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.0.split(',').filter_map(|entry| {
            let entry = entry.trim();
            let (name, value) = entry.split_once('=')?;
            let name = name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            Some((name, percent_decode(value.trim())))
        })
    }
}

impl<'de> serde::Deserialize<'de> for HeadersList {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(HeadersList(String::deserialize(deserializer)?))
    }
}

impl serde::Serialize for HeadersList {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl JsonSchema for HeadersList {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("HeadersList")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Validate for HeadersList {
    fn validate(&self, mut errors: apollo_configuration::ErrorCollector<'_>) {
        for entry in self.0.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            match entry.split_once('=') {
                None => {
                    errors.report_simple(format!("invalid header entry {entry:?}: missing '='"));
                }
                Some((name, _)) if name.trim().is_empty() => {
                    errors.report_simple(format!(
                        "invalid header entry {entry:?}: name must not be empty"
                    ));
                }
                Some((name, _)) => {
                    if name.trim().parse::<http::HeaderName>().is_err() {
                        errors.report_simple(format!("invalid header name {name:?}"));
                    }
                }
            }
        }
    }
}

/// Percent-decodes a string, leaving non-encoded characters as-is.
fn percent_decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hi = chars.next();
            let lo = chars.next();
            if let (Some(hi), Some(lo)) = (hi, lo) {
                if let Ok(byte) = u8::from_str_radix(&format!("{hi}{lo}"), 16) {
                    out.push(byte as char);
                    continue;
                }
                out.push('%');
                out.push(hi);
                out.push(lo);
            } else {
                out.push('%');
            }
        } else {
            out.push(c);
        }
    }
    out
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
        let pairs: Vec<_> = cfg.headers_list.as_ref().unwrap().iter().collect();
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&("api-key".to_string(), "abc123".to_string())));
        assert!(pairs.contains(&("x-tenant".to_string(), "my-org".to_string())));
    }

    #[test]
    fn otlp_grpc_temporality_preference_delta() {
        let cfg = parse_otlp_grpc("            temporality_preference: delta");
        assert_eq!(cfg.temporality_preference, TemporalityPreference::Delta);
    }

    // --- HeadersList unit tests ---

    fn headers_list(s: &str) -> HeadersList {
        HeadersList::new(s)
    }

    #[test]
    fn headers_list_iter_basic() {
        let pairs: Vec<_> = headers_list("x-api-key=secret,x-tenant=my-org").iter().collect();
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&("x-api-key".to_string(), "secret".to_string())));
        assert!(pairs.contains(&("x-tenant".to_string(), "my-org".to_string())));
    }

    #[test]
    fn headers_list_iter_percent_decoded() {
        let pairs: Vec<_> = headers_list("x-value=hello%20world,x-eq=a%3Db").iter().collect();
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&("x-value".to_string(), "hello world".to_string())));
        assert!(pairs.contains(&("x-eq".to_string(), "a=b".to_string())));
    }

    #[test]
    fn headers_list_iter_value_containing_equals() {
        // split_once('=') splits on first '=', so base64 padding is preserved in value
        let pairs: Vec<_> = headers_list("authorization=Basic dXNlcjpwYXNz").iter().collect();
        assert_eq!(
            pairs,
            vec![("authorization".to_string(), "Basic dXNlcjpwYXNz".to_string())]
        );
    }

    #[test]
    fn headers_list_iter_skips_entry_without_equals() {
        let pairs: Vec<_> = headers_list("no-equals,x-key=value").iter().collect();
        assert_eq!(pairs, vec![("x-key".to_string(), "value".to_string())]);
    }

    #[test]
    fn headers_list_iter_skips_empty_name() {
        let pairs: Vec<_> = headers_list("=value,x-key=ok").iter().collect();
        assert_eq!(pairs, vec![("x-key".to_string(), "ok".to_string())]);
    }

    #[test]
    fn headers_list_iter_percent_decode_invalid_sequence_left_as_is() {
        let pairs: Vec<_> = headers_list("x-a=%ZZtest,x-b=end%").iter().collect();
        assert!(pairs.contains(&("x-a".to_string(), "%ZZtest".to_string())));
        assert!(pairs.contains(&("x-b".to_string(), "end%".to_string())));
    }

    #[test]
    fn headers_list_validate_rejects_entry_without_equals() {
        let result = parse_yaml::<OpenTelemetryConfig>(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: \"no-equals\"
            "},
            &Default::default(),
        );
        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(err.contains("missing '='"), "expected missing '=' error, got: {err}");
    }

    #[test]
    fn headers_list_validate_rejects_invalid_header_name() {
        let result = parse_yaml::<OpenTelemetryConfig>(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: \"inv alid name=value\"
            "},
            &Default::default(),
        );
        assert!(result.is_err());
        let err = format!("{:?}", result.unwrap_err());
        assert!(
            err.contains("invalid header name"),
            "expected invalid header name error, got: {err}"
        );
    }
}
