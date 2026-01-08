//! OTLP exporter builders.
//!
//! Converts OTLP configuration into actual OpenTelemetry exporters.

use std::collections::HashMap;

use crate::config::{OtlpGrpcExporterConfig, OtlpHttpExporterConfig};
use crate::error::InitError;

#[cfg(feature = "otlp")]
use opentelemetry_otlp::{WithExportConfig, WithHttpConfig, WithTonicConfig};

/// Default OTLP HTTP endpoint for traces.
const DEFAULT_OTLP_HTTP_TRACES_ENDPOINT: &str = "http://localhost:4318/v1/traces";

/// Default OTLP HTTP endpoint for logs.
const DEFAULT_OTLP_HTTP_LOGS_ENDPOINT: &str = "http://localhost:4318/v1/logs";

/// Default OTLP HTTP endpoint for metrics.
const DEFAULT_OTLP_HTTP_METRICS_ENDPOINT: &str = "http://localhost:4318/v1/metrics";

/// Default OTLP gRPC endpoint.
const DEFAULT_OTLP_GRPC_ENDPOINT: &str = "http://localhost:4317";

/// Build HTTP headers from config as HashMap (what OTLP expects).
#[cfg(feature = "otlp")]
fn build_http_headers(config: &OtlpHttpExporterConfig) -> HashMap<String, String> {
    config
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Build gRPC metadata from config.
#[cfg(feature = "otlp")]
fn build_grpc_metadata(config: &OtlpGrpcExporterConfig) -> tonic::metadata::MetadataMap {
    let mut metadata = tonic::metadata::MetadataMap::new();
    for (key, value) in config.headers.iter() {
        if let (Ok(name), Ok(val)) = (
            key.parse::<tonic::metadata::MetadataKey<tonic::metadata::Ascii>>(),
            value.parse::<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>(),
        ) {
            metadata.insert(name, val);
        }
    }
    metadata
}

/// Configure common HTTP exporter settings.
#[cfg(feature = "otlp")]
fn configure_http_exporter<T: WithHttpConfig + WithExportConfig>(
    mut builder: T,
    config: &OtlpHttpExporterConfig,
    default_endpoint: &str,
) -> T {
    // Set endpoint
    let endpoint = config.endpoint.as_deref().unwrap_or(default_endpoint);
    builder = builder.with_endpoint(endpoint);

    // Set headers
    let headers = build_http_headers(config);
    if !headers.is_empty() {
        builder = builder.with_headers(headers);
    }

    builder
}

/// Configure common gRPC exporter settings.
#[cfg(feature = "otlp")]
fn configure_grpc_exporter<T: WithTonicConfig + WithExportConfig>(
    mut builder: T,
    config: &OtlpGrpcExporterConfig,
) -> T {
    // Set endpoint
    let endpoint = config
        .endpoint
        .as_deref()
        .unwrap_or(DEFAULT_OTLP_GRPC_ENDPOINT);
    builder = builder.with_endpoint(endpoint);

    // Set metadata
    let metadata = build_grpc_metadata(config);
    if !metadata.is_empty() {
        builder = builder.with_metadata(metadata);
    }

    builder
}

/// Build an OTLP HTTP span exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_span_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::SpanExporter;

    let builder = SpanExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_TRACES_ENDPOINT);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: e.to_string(),
    })
}

/// Build an OTLP HTTP log exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_log_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::LogExporter;

    let builder = LogExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_LOGS_ENDPOINT);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: e.to_string(),
    })
}

/// Build an OTLP HTTP metric exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_metric_exporter(
    config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::MetricExporter;

    let builder = MetricExporter::builder().with_http();
    let builder = configure_http_exporter(builder, config, DEFAULT_OTLP_HTTP_METRICS_ENDPOINT);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: e.to_string(),
    })
}

// Re-export for non-OTLP builds to provide stub errors
#[cfg(not(feature = "otlp"))]
pub fn build_otlp_span_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::SpanExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

#[cfg(not(feature = "otlp"))]
pub fn build_otlp_log_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::LogExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

#[cfg(not(feature = "otlp"))]
pub fn build_otlp_metric_exporter(
    _config: &OtlpHttpExporterConfig,
) -> Result<opentelemetry_stdout::MetricExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_http".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

/// Build an OTLP gRPC span exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_grpc_span_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::SpanExporter, InitError> {
    use opentelemetry_otlp::SpanExporter;

    let builder = SpanExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: e.to_string(),
    })
}

/// Build an OTLP gRPC log exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_grpc_log_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::LogExporter, InitError> {
    use opentelemetry_otlp::LogExporter;

    let builder = LogExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: e.to_string(),
    })
}

/// Build an OTLP gRPC metric exporter from configuration.
#[cfg(feature = "otlp")]
pub fn build_otlp_grpc_metric_exporter(
    config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_otlp::MetricExporter, InitError> {
    use opentelemetry_otlp::MetricExporter;

    let builder = MetricExporter::builder().with_tonic();
    let builder = configure_grpc_exporter(builder, config);

    builder.build().map_err(|e| InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: e.to_string(),
    })
}

// Stub implementations for non-OTLP builds
#[cfg(not(feature = "otlp"))]
pub fn build_otlp_grpc_span_exporter(
    _config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_stdout::SpanExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

#[cfg(not(feature = "otlp"))]
pub fn build_otlp_grpc_log_exporter(
    _config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_stdout::LogExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}

#[cfg(not(feature = "otlp"))]
pub fn build_otlp_grpc_metric_exporter(
    _config: &OtlpGrpcExporterConfig,
) -> Result<opentelemetry_stdout::MetricExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "otlp_grpc".to_string(),
        reason: "OTLP exporter requires the 'otlp' feature".to_string(),
    })
}
