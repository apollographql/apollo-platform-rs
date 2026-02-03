//! New Relic OTLP exporter builders.
//!
//! New Relic accepts OTLP data with authentication via the `Api-Key` header.
//!
//! See [New Relic OTLP documentation](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/)
//! for details on endpoints and authentication.

use crate::InitError;
use crate::config::exporters::{NewRelicGrpcExporterConfig, NewRelicHttpExporterConfig};

/// Build an HTTP span exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_http_span_exporter(
    config: &NewRelicHttpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| format!("{}/v1/traces", config.region.http_endpoint()));

    let mut headers = std::collections::HashMap::new();
    headers.insert("Api-Key".to_string(), config.license_key.unredact().clone());

    SpanExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC span exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_grpc_span_exporter(
    config: &NewRelicGrpcExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.license_key.unredact().parse() {
        metadata.insert("api-key", key);
    }

    SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_grpc".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP log exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_http_log_exporter(
    config: &NewRelicHttpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| format!("{}/v1/logs", config.region.http_endpoint()));

    let mut headers = std::collections::HashMap::new();
    headers.insert("Api-Key".to_string(), config.license_key.unredact().clone());

    LogExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC log exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_grpc_log_exporter(
    config: &NewRelicGrpcExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.license_key.unredact().parse() {
        metadata.insert("api-key", key);
    }

    LogExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_grpc".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP metric exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_http_metric_exporter(
    config: &NewRelicHttpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| format!("{}/v1/metrics", config.region.http_endpoint()));

    let mut headers = std::collections::HashMap::new();
    headers.insert("Api-Key".to_string(), config.license_key.unredact().clone());

    MetricExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC metric exporter for New Relic.
///
/// See [New Relic OTLP endpoint configuration](https://docs.newrelic.com/docs/opentelemetry/best-practices/opentelemetry-otlp/#endpoint-selection).
pub(crate) fn build_grpc_metric_exporter(
    config: &NewRelicGrpcExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.license_key.unredact().parse() {
        metadata.insert("api-key", key);
    }

    MetricExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "new_relic_grpc".to_string(),
            reason: e.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;
    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    fn get_new_relic_http_config(config: &OpenTelemetryConfig) -> &NewRelicHttpExporterConfig {
        let provider = config.tracer_provider.as_ref().unwrap();
        match &provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::NewRelicHttp(nr) => nr,
                _ => panic!("Expected NewRelicHttp exporter"),
            },
            _ => panic!("Expected Batch processor"),
        }
    }

    fn get_new_relic_grpc_config(config: &OpenTelemetryConfig) -> &NewRelicGrpcExporterConfig {
        let provider = config.tracer_provider.as_ref().unwrap();
        match &provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::NewRelicGrpc(nr) => nr,
                _ => panic!("Expected NewRelicGrpc exporter"),
            },
            _ => panic!("Expected Batch processor"),
        }
    }

    #[test]
    fn build_http_span_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_http_config(&config);
        let result = build_http_span_exporter(nr);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_span_exporter_eu_region() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            region: eu
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_http_config(&config);
        let result = build_http_span_exporter(nr);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_log_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_http_config(&config);
        let result = build_http_log_exporter(nr);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_metric_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_http:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_http_config(&config);
        let result = build_http_metric_exporter(nr);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_span_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_grpc:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_grpc_config(&config);
        let result = build_grpc_span_exporter(nr);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_span_exporter_eu_region() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_grpc:
                            license_key: test-license-key
                            region: eu
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_grpc_config(&config);
        let result = build_grpc_span_exporter(nr);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_log_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_grpc:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_grpc_config(&config);
        let result = build_grpc_log_exporter(nr);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_metric_exporter_from_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          new_relic_grpc:
                            license_key: test-license-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let nr = get_new_relic_grpc_config(&config);
        let result = build_grpc_metric_exporter(nr);
        assert!(result.is_ok());
    }
}
