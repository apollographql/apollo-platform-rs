//! Honeycomb OTLP exporter builders.
//!
//! Honeycomb accepts OTLP data with authentication via the `x-honeycomb-team` header.
//!
//! See [Honeycomb OpenTelemetry documentation](https://docs.honeycomb.io/send-data/opentelemetry/)
//! for details on endpoints and authentication.

use crate::InitError;
use crate::config::exporters::{HoneycombGrpcExporterConfig, HoneycombHttpExporterConfig};

/// Build an HTTP span exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_http_span_exporter(
    config: &HoneycombHttpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.traces_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert(
        "x-honeycomb-team".to_string(),
        config.api_key.unredact().clone(),
    );
    if let Some(dataset) = &config.dataset {
        headers.insert("x-honeycomb-dataset".to_string(), dataset.clone());
    }

    SpanExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC span exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_grpc_span_exporter(
    config: &HoneycombGrpcExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.api_key.unredact().parse() {
        metadata.insert("x-honeycomb-team", key);
    }
    if let Some(dataset) = &config.dataset
        && let Ok(val) = dataset.parse()
    {
        metadata.insert("x-honeycomb-dataset", val);
    }

    SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_grpc".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP log exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_http_log_exporter(
    config: &HoneycombHttpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.logs_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert(
        "x-honeycomb-team".to_string(),
        config.api_key.unredact().clone(),
    );
    if let Some(dataset) = &config.dataset {
        headers.insert("x-honeycomb-dataset".to_string(), dataset.clone());
    }

    LogExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC log exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_grpc_log_exporter(
    config: &HoneycombGrpcExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.api_key.unredact().parse() {
        metadata.insert("x-honeycomb-team", key);
    }
    if let Some(dataset) = &config.dataset
        && let Ok(val) = dataset.parse()
    {
        metadata.insert("x-honeycomb-dataset", val);
    }

    LogExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_grpc".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP metric exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_http_metric_exporter(
    config: &HoneycombHttpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.metrics_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert(
        "x-honeycomb-team".to_string(),
        config.api_key.unredact().clone(),
    );
    if let Some(dataset) = &config.dataset {
        headers.insert("x-honeycomb-dataset".to_string(), dataset.clone());
    }

    MetricExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_http".to_string(),
            reason: e.to_string(),
        })
}

/// Build a gRPC metric exporter for Honeycomb.
///
/// See [Honeycomb OTLP configuration](https://docs.honeycomb.io/send-data/opentelemetry/opentelemetry-collector/).
pub(crate) fn build_grpc_metric_exporter(
    config: &HoneycombGrpcExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithTonicConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.region.grpc_endpoint().to_string());

    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Ok(key) = config.api_key.unredact().parse() {
        metadata.insert("x-honeycomb-team", key);
    }
    if let Some(dataset) = &config.dataset
        && let Ok(val) = dataset.parse()
    {
        metadata.insert("x-honeycomb-dataset", val);
    }

    MetricExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint)
        .with_metadata(metadata)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "honeycomb_grpc".to_string(),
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

    fn get_honeycomb_http_config(config: &OpenTelemetryConfig) -> &HoneycombHttpExporterConfig {
        let provider = config.tracer_provider.as_ref().unwrap();
        match &provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::HoneycombHttp(hc) => hc,
                _ => panic!("Expected HoneycombHttp exporter"),
            },
            _ => panic!("Expected Batch processor"),
        }
    }

    fn get_honeycomb_grpc_config(config: &OpenTelemetryConfig) -> &HoneycombGrpcExporterConfig {
        let provider = config.tracer_provider.as_ref().unwrap();
        match &provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::HoneycombGrpc(hc) => hc,
                _ => panic!("Expected HoneycombGrpc exporter"),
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
                          honeycomb_http:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_http_config(&config);
        let result = build_http_span_exporter(hc);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_span_exporter_with_dataset() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          honeycomb_http:
                            api_key: test-api-key
                            region: eu
                            dataset: my-dataset
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_http_config(&config);
        let result = build_http_span_exporter(hc);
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
                          honeycomb_http:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_http_config(&config);
        let result = build_http_log_exporter(hc);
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
                          honeycomb_http:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_http_config(&config);
        let result = build_http_metric_exporter(hc);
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
                          honeycomb_grpc:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_grpc_config(&config);
        let result = build_grpc_span_exporter(hc);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_span_exporter_with_dataset() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          honeycomb_grpc:
                            api_key: test-api-key
                            region: eu
                            dataset: my-dataset
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_grpc_config(&config);
        let result = build_grpc_span_exporter(hc);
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
                          honeycomb_grpc:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_grpc_config(&config);
        let result = build_grpc_log_exporter(hc);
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
                          honeycomb_grpc:
                            api_key: test-api-key
                            region: us
            "},
            &Default::default(),
        )
        .unwrap();

        let hc = get_honeycomb_grpc_config(&config);
        let result = build_grpc_metric_exporter(hc);
        assert!(result.is_ok());
    }
}
