//! OTLP exporter builders.
//!
//! Converts OTLP configuration into OpenTelemetry exporters.

use std::collections::HashMap;

use opentelemetry_sdk::metrics::Temporality;

use crate::InitError;
use crate::config::exporters::{
    Header, HeadersList, OtlpGrpcExporterConfig, OtlpHttpExporterConfig, TemporalityPreference,
};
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

/// Build HTTP headers from config as HashMap.
fn build_http_headers(
    headers: &[Header],
    headers_list: Option<&HeadersList>,
) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = headers
        .iter()
        .filter_map(|h| {
            h.value
                .unredact()
                .to_str()
                .ok()
                .map(|v| (h.name.to_string(), v.to_string()))
        })
        .collect();
    if let Some(list) = headers_list {
        for (name, value) in list.iter() {
            // `headers` takes priority over `headers_list` per the spec.
            map.entry(name).or_insert(value);
        }
    }
    map
}

/// Build gRPC metadata from config headers.
fn build_grpc_metadata(
    headers: &[Header],
    headers_list: Option<&HeadersList>,
) -> tonic::metadata::MetadataMap {
    let mut metadata = tonic::metadata::MetadataMap::new();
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
    if let Some(list) = headers_list {
        for (name, value) in list.iter() {
            if let (Ok(key), Ok(val)) = (
                name.parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>(),
                value.parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>(),
            ) {
                // `headers` takes priority over `headers_list` per the spec.
                if !metadata.contains_key(&key) {
                    metadata.insert(key, val);
                }
            }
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
    let headers = build_http_headers(&config.headers, config.headers_list.as_ref());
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
    let metadata = build_grpc_metadata(&config.headers, config.headers_list.as_ref());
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
    fn build_http_metric_exporter_with_base2_exponential_histogram() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                meter_provider:
                  readers:
                    - periodic:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
                            default_histogram_aggregation: base2_exponential_bucket_histogram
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
    fn test_build_http_headers() {
        use apollo_configuration::types::{HeaderName, HeaderValue};

        let headers = vec![
            crate::config::exporters::Header {
                name: HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap()),
                value: apollo_redaction::Redacted::new(HeaderValue::from(
                    http::HeaderValue::from_static("secret"),
                )),
            },
            crate::config::exporters::Header {
                name: HeaderName::from("x-tenant".parse::<http::HeaderName>().unwrap()),
                value: apollo_redaction::Redacted::new(HeaderValue::from(
                    http::HeaderValue::from_static("tenant-1"),
                )),
            },
        ];

        let result = build_http_headers(&headers, None);
        assert_eq!(result.len(), 2);
        assert_eq!(result.get("x-api-key"), Some(&"secret".to_string()));
        assert_eq!(result.get("x-tenant"), Some(&"tenant-1".to_string()));
    }

    #[test]
    fn test_headers_list_parsed_and_merged() {
        use apollo_configuration::types::{HeaderName, HeaderValue};

        let headers = vec![crate::config::exporters::Header {
            name: HeaderName::from("x-existing".parse::<http::HeaderName>().unwrap()),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("from-headers"),
            )),
        }];

        let list = HeadersList::new("x-api-key=secret123,x-tenant=my-org");
        let result = build_http_headers(&headers, Some(&list));
        assert_eq!(result.len(), 3);
        assert_eq!(result.get("x-existing"), Some(&"from-headers".to_string()));
        assert_eq!(result.get("x-api-key"), Some(&"secret123".to_string()));
        assert_eq!(result.get("x-tenant"), Some(&"my-org".to_string()));
    }

    #[test]
    fn test_headers_takes_priority_over_headers_list_on_duplicate_key() {
        use apollo_configuration::types::{HeaderName, HeaderValue};

        let headers = vec![crate::config::exporters::Header {
            name: HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap()),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("from-headers"),
            )),
        }];

        let list = HeadersList::new("x-api-key=from-headers-list");
        let result = build_http_headers(&headers, Some(&list));
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("x-api-key"), Some(&"from-headers".to_string()));
    }

    #[test]
    fn test_build_grpc_metadata() {
        use apollo_configuration::types::{HeaderName, HeaderValue};

        let headers = vec![crate::config::exporters::Header {
            name: HeaderName::from("x-api-key".parse::<http::HeaderName>().unwrap()),
            value: apollo_redaction::Redacted::new(HeaderValue::from(
                http::HeaderValue::from_static("secret"),
            )),
        }];

        let result = build_grpc_metadata(&headers, None);
        assert!(!result.is_empty());
    }

    #[test]
    fn test_build_grpc_metadata_with_headers_list() {
        let list = HeadersList::new("x-api-key=secret,x-tenant=my-org");
        let result = build_grpc_metadata(&[], Some(&list));
        assert!(result.get("x-api-key").is_some());
        assert!(result.get("x-tenant").is_some());
    }

    #[test]
    fn temporality_preference_conversion() {
        use opentelemetry_sdk::metrics::Temporality;
        use crate::config::exporters::TemporalityPreference;

        assert_eq!(Temporality::from(TemporalityPreference::Cumulative), Temporality::Cumulative);
        assert_eq!(Temporality::from(TemporalityPreference::Delta), Temporality::Delta);
        assert_eq!(Temporality::from(TemporalityPreference::LowMemory), Temporality::LowMemory);
    }
}
