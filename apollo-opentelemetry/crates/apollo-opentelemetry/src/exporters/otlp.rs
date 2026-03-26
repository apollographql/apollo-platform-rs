//! OTLP exporter builders.
//!
//! Converts OTLP configuration into OpenTelemetry exporters.

use std::collections::HashMap;

use opentelemetry_sdk::metrics::Temporality;

use crate::InitError;
use crate::config::exporters::{
    Header, HeadersList, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, TemporalityPreference,
};
use apollo_configuration::types::{HeaderName, HeaderValue};
use crate::error::ExporterKind;

impl From<TemporalityPreference> for Temporality {
    fn from(value: TemporalityPreference) -> Self {
        match value {
            TemporalityPreference::Cumulative => Temporality::Cumulative,
            TemporalityPreference::Delta => Temporality::Delta,
            TemporalityPreference::LowMemory => Temporality::LowMemory,
        }
    }
}

/// Default OTLP HTTP endpoint for traces.
const DEFAULT_OTLP_HTTP_TRACES_ENDPOINT: &str = "http://localhost:4318/v1/traces";

/// Default OTLP HTTP endpoint for logs.
const DEFAULT_OTLP_HTTP_LOGS_ENDPOINT: &str = "http://localhost:4318/v1/logs";

/// Default OTLP HTTP endpoint for metrics.
const DEFAULT_OTLP_HTTP_METRICS_ENDPOINT: &str = "http://localhost:4318/v1/metrics";

/// Build final HTTP headers from config, merging `headers_list` and `headers`.
///
/// `headers_list` entries are inserted first; `headers` entries take priority on duplicate keys.
fn build_final_headers(
    headers: &[Header],
    headers_list: &HeadersList,
) -> HashMap<HeaderName, HeaderValue> {
    let mut map = HashMap::new();
    for (name, value) in headers_list.iter() {
        if let (Ok(name), Ok(value)) = (
            name.parse::<http::HeaderName>().map(HeaderName::from),
            http::HeaderValue::from_str(&value).map(HeaderValue::from),
        ) {
            map.insert(name, value);
        }
    }
    for h in headers {
        map.insert(h.name.clone(), h.value.unredact().clone());
    }
    map
}

/// Build gRPC metadata from config headers.
///
/// `headers_list` entries are inserted first; `headers` entries take priority on duplicate keys.
fn build_grpc_metadata(
    headers: &[Header],
    headers_list: &HeadersList,
) -> tonic::metadata::MetadataMap {
    let mut metadata = tonic::metadata::MetadataMap::new();
    for (name, value) in headers_list.iter() {
        if let (Ok(key), Ok(val)) = (
            name.parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>(),
            value.parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>(),
        ) {
            metadata.insert(key, val);
        }
    }
    for header in headers {
        let Ok(value_str) = header.value.unredact().to_str() else {
            continue;
        };
        if let (Ok(name), Ok(val)) = (
            header
                .name
                .to_string()
                .parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>(),
            value_str.parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>(),
        ) {
            metadata.insert(name, val);
        }
    }
    metadata
}

/// Configure common HTTP exporter settings.
fn configure_http_exporter<T>(
    mut builder: T,
    config: &OtlpHttpExporterConfig,
    default_endpoint: &str,
) -> T
where
    T: opentelemetry_otlp::WithHttpConfig + opentelemetry_otlp::WithExportConfig,
{
    // Set endpoint - use the base endpoint from config, the signal path is added by the builder
    let path = config.endpoint.path();
    let endpoint = if path.ends_with("/v1/traces")
        || path.ends_with("/v1/logs")
        || path.ends_with("/v1/metrics")
    {
        config.endpoint.as_str().to_string()
    } else {
        // Append the signal-specific path from the default endpoint
        let signal_path = default_endpoint
            .strip_prefix("http://localhost:4318")
            .unwrap_or("");
        format!("{}{}", config.endpoint, signal_path)
    };
    builder = builder.with_endpoint(endpoint);

    // Set headers
    let headers: HashMap<String, String> = build_final_headers(&config.headers, &config.headers_list)
        .into_iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|v| (name.to_string(), v.to_string())))
        .collect();
    if !headers.is_empty() {
        builder = builder.with_headers(headers);
    }

    builder
}

/// Configure common gRPC exporter settings.
fn configure_grpc_exporter<T>(mut builder: T, config: &OtlpGrpcExporterConfig) -> T
where
    T: opentelemetry_otlp::WithTonicConfig + opentelemetry_otlp::WithExportConfig,
{
    // Set endpoint
    builder = builder.with_endpoint(config.endpoint.as_str());

    // Set metadata
    let metadata = build_grpc_metadata(&config.headers, &config.headers_list);
    if !metadata.is_empty() {
        builder = builder.with_metadata(metadata);
    }

    builder
}

/// Build an OTLP HTTP span exporter from configuration.
pub(crate) fn build_otlp_span_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::SpanExporter;

    let builder = SpanExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_TRACES_ENDPOINT);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpHttp,
        reason: e.to_string(),
    })
}

/// Build an OTLP HTTP log exporter from configuration.
pub(crate) fn build_otlp_log_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::LogExporter;

    let builder = LogExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_LOGS_ENDPOINT);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpHttp,
        reason: e.to_string(),
    })
}

/// Build an OTLP HTTP metric exporter from configuration.
pub(crate) fn build_otlp_metric_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::MetricExporter;

    let builder = MetricExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_METRICS_ENDPOINT);
    let builder = builder.with_temporality(config.temporality_preference.into());

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpHttp,
        reason: e.to_string(),
    })
}

/// Build an OTLP gRPC span exporter from configuration.
pub(crate) fn build_otlp_grpc_span_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::SpanExporter;

    let builder = SpanExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpGrpc,
        reason: e.to_string(),
    })
}

/// Build an OTLP gRPC log exporter from configuration.
pub(crate) fn build_otlp_grpc_log_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::LogExporter;

    let builder = LogExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpGrpc,
        reason: e.to_string(),
    })
}

/// Build an OTLP gRPC metric exporter from configuration.
pub(crate) fn build_otlp_grpc_metric_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::MetricExporter;

    let builder = MetricExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);
    let builder = builder.with_temporality(config.temporality_preference.into());

    builder.build().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::OtlpGrpc,
        reason: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;
    use crate::config::OpenTelemetryConfig;

    #[test]
    fn build_http_span_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let crate::config::traces::SpanProcessor::Batch(batch) =
            &config.tracer_provider.processors[0]
        else {
            panic!("Expected Batch processor");
        };
        let crate::config::SpanExporter::OtlpHttp(otlp_config) = &batch.exporter else {
            panic!("Expected OtlpHttp exporter");
        };
        assert!(build_otlp_span_exporter(otlp_config).is_ok());
    }

    #[test]
    fn build_http_log_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                logger_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let crate::config::logs::LogRecordProcessor::Batch(batch) =
            &config.logger_provider.processors[0]
        else {
            panic!("Expected Batch processor");
        };
        let crate::config::LogExporter::OtlpHttp(otlp_config) = &batch.exporter else {
            panic!("Expected OtlpHttp exporter");
        };
        assert!(build_otlp_log_exporter(otlp_config).is_ok());
    }

    #[test]
    fn build_http_metric_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let crate::config::metrics::MetricReader::Periodic(periodic) =
            &config.meter_provider.readers[0]
        else {
            panic!("Expected Periodic reader");
        };
        let crate::config::MetricExporter::OtlpHttp(otlp_config) = &periodic.exporter else {
            panic!("Expected OtlpHttp exporter");
        };
        assert!(build_otlp_metric_exporter(otlp_config).is_ok());
    }

    #[test]
    fn test_build_final_headers() {
        use crate::config::exporters::HeadersList;

        let key_api = HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap());
        let key_tenant = HeaderName::from("x-tenant".parse::<http::HeaderName>().unwrap());
        let headers = vec![
            crate::config::exporters::Header {
                name: key_api.clone(),
                value: apollo_redaction::Redacted::new(HeaderValue::from(
                    http::HeaderValue::from_static("secret"),
                )),
            },
            crate::config::exporters::Header {
                name: key_tenant.clone(),
                value: apollo_redaction::Redacted::new(HeaderValue::from(
                    http::HeaderValue::from_static("tenant-1"),
                )),
            },
        ];

        let result = build_final_headers(&headers, &HeadersList::default());
        assert_eq!(result.len(), 2);
        assert_eq!(result[&key_api].to_str().unwrap(), "secret");
        assert_eq!(result[&key_tenant].to_str().unwrap(), "tenant-1");
    }

    #[test]
    fn test_build_final_headers_list_merges_and_headers_wins() {
        use crate::config::exporters::HeadersList;

        let key_api = HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap());
        let key_from_list = HeaderName::from("x-from-list".parse::<http::HeaderName>().unwrap());
        // headers_list sets x-api-key and x-from-list; headers overrides x-api-key
        let list = HeadersList::new("x-api-key=from-list,x-from-list=only-list");
        let headers = vec![crate::config::exporters::Header {
            name: key_api.clone(),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("from-headers"),
            )),
        }];

        let result = build_final_headers(&headers, &list);
        assert_eq!(result.len(), 2);
        assert_eq!(result[&key_api].to_str().unwrap(), "from-headers");
        assert_eq!(result[&key_from_list].to_str().unwrap(), "only-list");
    }

    #[test]
    fn test_build_grpc_metadata() {
        use crate::config::exporters::HeadersList;

        let headers = vec![crate::config::exporters::Header {
            name: HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap()),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("secret"),
            )),
        }];

        let result = build_grpc_metadata(&headers, &HeadersList::default());
        assert!(!result.is_empty());
    }

    #[test]
    fn test_build_grpc_metadata_list_merges_and_headers_wins() {
        use crate::config::exporters::HeadersList;

        let list = HeadersList::new("x-api-key=from-list,x-from-list=only-list");
        let headers = vec![crate::config::exporters::Header {
            name: HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap()),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("from-headers"),
            )),
        }];

        let result = build_grpc_metadata(&headers, &list);
        assert_eq!(
            result.get("x-api-key").unwrap().to_str().unwrap(),
            "from-headers"
        );
        assert_eq!(
            result.get("x-from-list").unwrap().to_str().unwrap(),
            "only-list"
        );
    }

    #[test]
    fn build_http_metric_exporter_with_temporality_delta() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
                            temporality_preference: delta
            "},
            &Default::default(),
        )
        .unwrap();

        let crate::config::metrics::MetricReader::Periodic(periodic) =
            &config.meter_provider.readers[0]
        else {
            panic!("Expected Periodic reader");
        };
        let crate::config::MetricExporter::OtlpHttp(otlp_config) = &periodic.exporter else {
            panic!("Expected OtlpHttp exporter");
        };
        assert!(build_otlp_metric_exporter(otlp_config).is_ok());
    }

    #[test]
    fn temporality_preference_conversion() {
        use crate::config::exporters::TemporalityPreference;
        use opentelemetry_sdk::metrics::Temporality;

        assert_eq!(
            Temporality::from(TemporalityPreference::Cumulative),
            Temporality::Cumulative
        );
        assert_eq!(
            Temporality::from(TemporalityPreference::Delta),
            Temporality::Delta
        );
        assert_eq!(
            Temporality::from(TemporalityPreference::LowMemory),
            Temporality::LowMemory
        );
    }
}
