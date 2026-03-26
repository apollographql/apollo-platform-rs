//! OTLP exporter configuration.
//!
//! See the [OTel declarative configuration schema](https://github.com/open-telemetry/opentelemetry-configuration/blob/main/schema-docs.md#otlphttpexporter)
//! for the full field reference.

use std::borrow::Cow;

use apollo_configuration::configuration;
use apollo_configuration::types::{HeaderName, HeaderValue, Url};
use apollo_redaction::Redacted;
use percent_encoding::percent_decode_str;
use schemars::JsonSchema;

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
    /// Endpoint URL. Signal paths (`/v1/traces`, `/v1/metrics`, `/v1/logs`) are appended to this.
    ///
    /// Default: `http://localhost:4318`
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
    pub(crate) headers_list: HeadersList,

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

    /// Headers as a comma-separated list of `name=value` pairs, with values percent-encoded.
    ///
    /// Example: `"api-key=abc123,x-tenant=my-org"`.
    /// Merged with `headers`; `headers` takes priority on duplicate keys.
    pub(crate) headers_list: HeadersList,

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

/// Headers as a comma-separated list of `name=value` pairs, with values percent-encoded.
///
/// Example: `"api-key=abc123,x-tenant=my%2Dorg"`.
///
/// `headers` takes priority over `headers_list` on duplicate keys.
#[derive(Clone, Default, Debug)]
pub(crate) struct HeadersList(Redacted<String>);

impl HeadersList {
    /// Returns an iterator over [`Header`] values.
    ///
    /// Entries with a missing `=`, an empty name, or an invalid header name or
    /// value are skipped; invalid entries are also reported as validation errors
    /// when the config is parsed.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Header> + '_ {
        self.0.unredact().split(',').filter_map(|entry| {
            let entry = entry.trim();
            let (name, value) = entry.split_once('=')?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let name = name
                .parse::<http::HeaderName>()
                .ok()
                .map(HeaderName::from)?;
            let decoded = percent_decode_str(value.trim())
                .decode_utf8_lossy()
                .into_owned();
            let value = http::HeaderValue::from_str(&decoded)
                .ok()
                .map(HeaderValue::from)?;
            Some(Header {
                name,
                value: Redacted::new(value),
            })
        })
    }
}

#[cfg(test)]
impl HeadersList {
    pub(crate) fn new(s: impl Into<String>) -> Self {
        HeadersList(Redacted::new(s.into()))
    }
}

impl<'de> serde::Deserialize<'de> for HeadersList {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(HeadersList(Redacted::new(String::deserialize(
            deserializer,
        )?)))
    }
}

impl serde::Serialize for HeadersList {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.unredact().serialize(serializer)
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

impl apollo_configuration::Validate for HeadersList {
    fn validate(&self, mut errors: apollo_configuration::ErrorCollector<'_>) {
        for entry in self.0.unredact().split(',') {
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
        assert!(cfg.headers_list.iter().next().is_none());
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
        assert!(cfg.headers_list.iter().next().is_none());
        assert!(cfg.tls.is_none());
    }

    fn to_str_pairs(list: &HeadersList) -> Vec<(String, String)> {
        list.iter()
            .map(|h| {
                (
                    h.name.to_string(),
                    h.value.unredact().to_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn headers_list_iter_decodes_percent_encoded_values() {
        let list = HeadersList::new("x-api-key=abc123,x-tenant=my%2Dorg");
        assert_eq!(
            to_str_pairs(&list),
            vec![
                ("x-api-key".to_string(), "abc123".to_string()),
                ("x-tenant".to_string(), "my-org".to_string()),
            ]
        );
    }

    #[test]
    fn headers_list_iter_skips_missing_equals() {
        let list = HeadersList::new("no-equals,x-valid=value");
        assert_eq!(
            to_str_pairs(&list),
            vec![("x-valid".to_string(), "value".to_string())]
        );
    }

    #[test]
    fn headers_list_iter_skips_empty_name() {
        let list = HeadersList::new("=no-name,x-valid=value");
        assert_eq!(
            to_str_pairs(&list),
            vec![("x-valid".to_string(), "value".to_string())]
        );
    }

    #[test]
    fn headers_list_validate_rejects_missing_equals() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: no-equals
            "},
            &Default::default(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn headers_list_validate_rejects_empty_name() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: \"=no-name\"
            "},
            &Default::default(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn headers_list_validate_accepts_valid_entries() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: \"x-api-key=abc123,x-tenant=my-org\"
            "},
            &Default::default(),
        );
        assert!(result.is_ok());
    }

    #[test]
    fn headers_list_validate_rejects_invalid_header_name() {
        let result: Result<OpenTelemetryConfig, _> = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            headers_list: \"invalid name=value\"
            "},
            &Default::default(),
        );
        assert!(result.is_err());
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
