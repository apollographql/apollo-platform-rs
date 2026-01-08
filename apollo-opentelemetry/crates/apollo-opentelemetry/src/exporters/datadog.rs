//! Datadog native exporter builders.
//!
//! Converts Datadog configuration into actual OpenTelemetry exporters.

use crate::config::DatadogNativeExporterConfig;
use crate::error::InitError;

/// Default Datadog Agent endpoint.
const DEFAULT_DATADOG_AGENT_ENDPOINT: &str = "http://localhost:8126";

/// Build a Datadog native span exporter from configuration.
#[cfg(feature = "datadog")]
pub fn build_datadog_span_exporter(
    config: &DatadogNativeExporterConfig,
) -> Result<opentelemetry_datadog::DatadogExporter, InitError> {
    let endpoint = config
        .agent_endpoint
        .as_deref()
        .unwrap_or(DEFAULT_DATADOG_AGENT_ENDPOINT);

    opentelemetry_datadog::new_pipeline()
        .with_agent_endpoint(endpoint)
        .build_exporter()
        .map_err(|e| InitError::Exporter {
            exporter: "datadog_native".to_string(),
            reason: e.to_string(),
        })
}

// Stub implementation for non-datadog builds
#[cfg(not(feature = "datadog"))]
pub fn build_datadog_span_exporter(
    _config: &DatadogNativeExporterConfig,
) -> Result<opentelemetry_stdout::SpanExporter, InitError> {
    Err(InitError::Exporter {
        exporter: "datadog_native".to_string(),
        reason: "Datadog exporter requires the 'datadog' feature".to_string(),
    })
}
