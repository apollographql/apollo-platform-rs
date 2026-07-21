//! Datadog native agent exporter builder.
//!
//! Sends traces to the local Datadog agent over the native msgpack protocol.

use opentelemetry_datadog::{ApiVersion, DatadogExporter, new_pipeline};

use crate::InitError;
use crate::config::exporters::DatadogNativeConfig;
use crate::error::ExporterKind;
use crate::exporters::datadog_rate_feedback::RateFeedbackClient;

/// Build a span exporter that sends traces to the local Datadog agent using the
/// native msgpack protocol.
///
/// `service_name`, when provided, sets the Datadog `service` field on all spans.
/// Pass the `service.name` value from the OpenTelemetry resource.
///
/// When `rate_feedback` is `Some`, adaptive rate feedback is enabled: sampling
/// rates from the agent's flush responses update the attached [`RateTable`].
///
/// # Errors
/// Returns [`InitError::Exporter`] if the exporter cannot be constructed.
///
/// [`RateTable`]: crate::providers::rate_table::RateTable
pub(crate) fn build_datadog_span_exporter(
    config: &DatadogNativeConfig,
    service_name: Option<&str>,
    rate_feedback: Option<RateFeedbackClient>,
) -> Result<DatadogExporter, InitError> {
    let mut pipeline = new_pipeline()
        .with_agent_endpoint(config.endpoint.as_str().trim_end_matches('/'))
        // v0.5 packs string tables to reduce payload size.
        .with_api_version(ApiVersion::Version05)
        // span.name has been restored to the low-cardinality starting name by
        // DatadogSpanRenamingProcessor — use it directly as the Datadog operation name.
        .with_name_mapping(|span, _config| span.name.as_ref())
        // resource.name is set by the processor only when the span received a more
        // specific name via update_name; fall back to span.name when it is absent.
        .with_resource_mapping(|span, _config| {
            str_attr(span, "resource.name").unwrap_or(span.name.as_ref())
        });

    if let Some(name) = service_name {
        pipeline = pipeline.with_service_name(name);
    }

    if let Some(client) = rate_feedback {
        pipeline = pipeline.with_http_client(client);
    }

    pipeline.build_exporter().map_err(|e| InitError::Exporter {
        exporter: ExporterKind::DatadogNative,
        reason: e.to_string(),
    })
}

// Returns the string value of a span attribute by key, or None if absent or not a string.
fn str_attr<'a>(span: &'a opentelemetry_sdk::trace::SpanData, key: &str) -> Option<&'a str> {
    span.attributes.iter().find_map(|kv| {
        if kv.key.as_str() == key {
            match &kv.value {
                opentelemetry::Value::String(s) => Some(s.as_ref()),
                _ => None,
            }
        } else {
            None
        }
    })
}
