//! Telemetry provider builders.
//!
//! This module contains builders that create OpenTelemetry SDK providers from configuration.

#[cfg(feature = "datadog")]
pub(crate) mod datadog_agent_sampler;
pub(crate) mod logs;
pub(crate) mod metrics;
#[cfg(feature = "datadog")]
pub(crate) mod rate_table;
pub(crate) mod traces;
