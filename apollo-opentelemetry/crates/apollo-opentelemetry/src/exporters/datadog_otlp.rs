//! Datadog OTLP exporter builders.
//!
//! See [Datadog OTLP Ingest](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/)
//! for endpoint URLs and authentication requirements.

use std::collections::HashMap;

use crate::InitError;
use crate::config::exporters::{DatadogOtlpGrpcConfig, DatadogOtlpHttpConfig};
use crate::error::ExporterKind;

/// Build an HTTP span exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP trace endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_http_span_exporter(
    config: &DatadogOtlpHttpConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithHttpConfig};

    SpanExporter::builder()
        .with_http()
        .with_endpoint(config.endpoint.as_str())
        .with_headers(http_headers(config)?)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: e.to_string(),
        })
}

/// Build a gRPC span exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP trace endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlpgrpc).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_grpc_span_exporter(
    config: &DatadogOtlpGrpcConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithTonicConfig};

    SpanExporter::builder()
        .with_tonic()
        .with_endpoint(config.endpoint.as_str())
        .with_metadata(grpc_metadata(config))
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: e.to_string(),
        })
}

/// Build an HTTP log exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP logs endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_http_log_exporter(
    config: &DatadogOtlpHttpConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithHttpConfig};

    LogExporter::builder()
        .with_http()
        .with_endpoint(config.endpoint.as_str())
        .with_headers(http_headers(config)?)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: e.to_string(),
        })
}

/// Build a gRPC log exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP logs endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlpgrpc).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_grpc_log_exporter(
    config: &DatadogOtlpGrpcConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithTonicConfig};

    LogExporter::builder()
        .with_tonic()
        .with_endpoint(config.endpoint.as_str())
        .with_metadata(grpc_metadata(config))
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: e.to_string(),
        })
}

/// Build an HTTP metric exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP metrics endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_http_metric_exporter(
    config: &DatadogOtlpHttpConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithHttpConfig};

    MetricExporter::builder()
        .with_http()
        .with_endpoint(config.endpoint.as_str())
        .with_headers(http_headers(config)?)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: e.to_string(),
        })
}

/// Build a gRPC metric exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP metrics endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlpgrpc).
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
pub(crate) fn build_grpc_metric_exporter(
    config: &DatadogOtlpGrpcConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithTonicConfig};

    MetricExporter::builder()
        .with_tonic()
        .with_endpoint(config.endpoint.as_str())
        .with_metadata(grpc_metadata(config))
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpGrpc,
            reason: e.to_string(),
        })
}

/// The HTTP headers that authenticate with Datadog's cloud intake; a local agent needs none.
fn http_headers(config: &DatadogOtlpHttpConfig) -> Result<HashMap<String, String>, InitError> {
    let Some(api_key) = &config.api_key else {
        return Ok(HashMap::new());
    };
    let api_key = api_key
        .unredact()
        .to_str()
        .map_err(|e| InitError::Exporter {
            exporter: ExporterKind::DatadogOtlpHttp,
            reason: e.to_string(),
        })?;
    Ok(HashMap::from([(
        "DD-API-KEY".to_string(),
        api_key.to_string(),
    )]))
}

/// The gRPC metadata that authenticates with Datadog's cloud intake; a local agent needs none.
fn grpc_metadata(config: &DatadogOtlpGrpcConfig) -> tonic::metadata::MetadataMap {
    let mut metadata = tonic::metadata::MetadataMap::new();
    if let Some(api_key) = &config.api_key {
        metadata.insert("dd-api-key", (**api_key.unredact()).clone());
    }
    metadata
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ConfigParser;

    use super::*;
    use crate::config::OpenTelemetryConfig;
    use crate::config::SpanExporter;
    use crate::config::traces::SpanProcessor;

    fn get_datadog_otlp_http_config(config: &OpenTelemetryConfig) -> &DatadogOtlpHttpConfig {
        match &config.tracer_provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::DatadogOtlpHttp(dd) => dd,
                _ => panic!("Expected DatadogOtlpHttp exporter"),
            },
            _ => panic!("Expected Batch processor"),
        }
    }

    fn get_datadog_otlp_grpc_config(config: &OpenTelemetryConfig) -> &DatadogOtlpGrpcConfig {
        match &config.tracer_provider.processors[0] {
            SpanProcessor::Batch(batch) => match &batch.exporter {
                SpanExporter::DatadogOtlpGrpc(dd) => dd,
                _ => panic!("Expected DatadogOtlpGrpc exporter"),
            },
            _ => panic!("Expected Batch processor"),
        }
    }

    #[test]
    fn build_http_span_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.com/api/v0.2/traces
            "})
            .unwrap();

        let dd = get_datadog_otlp_http_config(&config);
        let result = build_http_span_exporter(dd);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_span_exporter_eu_endpoint() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.eu/api/v0.2/traces
            "})
            .unwrap();

        let dd = get_datadog_otlp_http_config(&config);
        let result = build_http_span_exporter(dd);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_log_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            api_key: test-api-key
                            endpoint: https://http-intake.logs.datadoghq.com/api/v2/otlp/v1/logs
            "})
            .unwrap();

        let dd = get_datadog_otlp_http_config(&config);
        let result = build_http_log_exporter(dd);
        assert!(result.is_ok());
    }

    #[test]
    fn build_http_metric_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_http:
                            api_key: test-api-key
                            endpoint: https://api.datadoghq.com/api/v2/otlp/v1/metrics
            "})
            .unwrap();

        let dd = get_datadog_otlp_http_config(&config);
        let result = build_http_metric_exporter(dd);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_span_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_grpc:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.com:4317
            "})
            .unwrap();

        let dd = get_datadog_otlp_grpc_config(&config);
        let result = build_grpc_span_exporter(dd);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_log_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_grpc:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.com:4317
            "})
            .unwrap();

        let dd = get_datadog_otlp_grpc_config(&config);
        let result = build_grpc_log_exporter(dd);
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn build_grpc_metric_exporter_from_config() {
        let config: OpenTelemetryConfig = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(indoc::indoc! {"
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          datadog_otlp_grpc:
                            api_key: test-api-key
                            endpoint: https://trace-otlp.intake.datadoghq.com:4317
            "})
            .unwrap();

        let dd = get_datadog_otlp_grpc_config(&config);
        let result = build_grpc_metric_exporter(dd);
        assert!(result.is_ok());
    }
}
