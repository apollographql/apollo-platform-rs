//! Datadog span processors.
//!
//! Two span processors for Datadog integration:
//! - [`DatadogNativeSpanProcessor`] - For native Datadog exporter, uses trace state
//! - [`DatadogOtlpSpanProcessor`] - For OTLP to Datadog, uses span attributes

mod native;
mod otlp;

pub use native::DatadogNativeSpanProcessor;
pub use otlp::DatadogOtlpSpanProcessor;

/// Attribute key for Datadog measured spans (used by OTLP processor).
pub(crate) const DD_MEASURED_ATTRIBUTE: &str = "_dd.measured";

/// Attribute key for Datadog sampling priority (used by OTLP processor).
pub(crate) const DD_SAMPLING_PRIORITY_ATTRIBUTE: &str = "_dd.sampling_priority";
