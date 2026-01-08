//! Exporter builders.
//!
//! This module contains builders that convert configuration into actual OpenTelemetry exporters.

#[cfg(feature = "datadog")]
pub mod datadog;
pub mod otlp;

#[cfg(feature = "datadog")]
pub use datadog::*;
pub use otlp::*;
