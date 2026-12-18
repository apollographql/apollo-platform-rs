//! Telemetry provider builders.
//!
//! This module contains builders that create OpenTelemetry SDK providers from configuration.

#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
pub(crate) mod datadog_agent_sampler;
pub(crate) mod logs;
pub(crate) mod metrics;
pub(crate) mod traces;
