//! Datadog native agent exporter builder.
//!
//! Sends traces to the local Datadog agent over the native msgpack protocol.

use opentelemetry_datadog::{ApiVersion, DatadogExporter, new_pipeline};

use crate::InitError;
use crate::config::exporters::DatadogAgentConfig;
use crate::error::ExporterKind;

/// Build a span exporter that sends traces to the local Datadog agent using the
/// native msgpack protocol.
///
/// The exporter uses API version v0.5, which packs string tables to reduce
/// payload size. The endpoint is constructed from the configured URL with the
/// version-specific path appended automatically.
///
/// `service_name`, when provided, sets the Datadog `service` field on all spans.
/// Pass the `service.name` value from the OpenTelemetry resource so that the
/// Datadog service map matches what the resource declares.
pub(crate) fn build_datadog_span_exporter(
    config: &DatadogAgentConfig,
    service_name: Option<&str>,
) -> Result<DatadogExporter, InitError> {
    let mut pipeline = new_pipeline()
        .with_agent_endpoint(config.endpoint.as_str().trim_end_matches('/'))
        .with_api_version(ApiVersion::Version05);

    if let Some(name) = service_name {
        pipeline = pipeline.with_service_name(name);
    }

    pipeline.build_exporter().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::DatadogNative,
        reason: e.to_string(),
    })
}
