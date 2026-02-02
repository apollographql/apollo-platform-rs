//! Exporter builders.
//!
//! This module contains builders that convert configuration into OpenTelemetry exporters.

#[cfg(feature = "otlp")]
pub(crate) mod otlp;
