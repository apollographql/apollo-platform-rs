//! Datadog OTLP direct intake exporter builders.
//!
//! Sends telemetry directly to Datadog's OTLP intake endpoints without requiring the Datadog Agent.
//! Authentication is via the `DD-API-KEY` header.
//!
//! See [Datadog OTLP Ingest](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/)
//! for details on endpoints and authentication.

use crate::InitError;
use crate::config::exporters::DatadogOtlpExporterConfig;

/// Build an HTTP span exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP trace endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
pub(crate) fn build_span_exporter(
    config: &DatadogOtlpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::{SpanExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.site.otlp_traces_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert("DD-API-KEY".to_string(), config.api_key.unredact().clone());

    SpanExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "datadog_otlp".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP log exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP logs endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
pub(crate) fn build_log_exporter(
    config: &DatadogOtlpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::{LogExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.site.otlp_logs_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert("DD-API-KEY".to_string(), config.api_key.unredact().clone());

    LogExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "datadog_otlp".to_string(),
            reason: e.to_string(),
        })
}

/// Build an HTTP metric exporter for Datadog OTLP intake.
///
/// See [Datadog OTLP metrics endpoint](https://docs.datadoghq.com/opentelemetry/interoperability/otlp_ingest_in_the_agent/#sending-traces-metrics-and-logs-over-otlphttp).
pub(crate) fn build_metric_exporter(
    config: &DatadogOtlpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::{MetricExporter, WithExportConfig, WithHttpConfig};

    let endpoint = config
        .endpoint
        .clone()
        .unwrap_or_else(|| config.site.otlp_metrics_endpoint());

    let mut headers = std::collections::HashMap::new();
    headers.insert("DD-API-KEY".to_string(), config.api_key.unredact().clone());

    MetricExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|e| InitError::Exporter {
            exporter: "datadog_otlp".to_string(),
            reason: e.to_string(),
        })
}
