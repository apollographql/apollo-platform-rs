//! Exporter builders.
//!
//! This module contains builders that convert configuration into OpenTelemetry exporters.

pub(crate) mod instrumented;

#[cfg(feature = "otlp")]
pub(crate) mod otlp;

#[cfg(feature = "datadog")]
pub(crate) mod datadog;
#[cfg(feature = "datadog")]
pub(crate) mod datadog_rate_feedback;

#[cfg(feature = "datadog-otlp")]
pub(crate) mod datadog_otlp;

#[cfg(feature = "grafana-cloud")]
pub(crate) mod grafana_cloud;

#[cfg(feature = "honeycomb")]
pub(crate) mod honeycomb;

#[cfg(feature = "new-relic")]
pub(crate) mod new_relic;
