#![allow(dead_code)]

//! OpenTelemetry crate for Apollo platform.
//!
//! This crate provides a standard way to configure and use OpenTelemetry.
//!
//! # Getting Started
//!
//! Create telemetry from configuration:
//!
//! ```no_run
//! use apollo_configuration::parse_yaml;
//! use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let yaml = r#"
//!   tracer_provider:
//!     processors:
//!       - batch:
//!           exporter:
//!             otlp_http:
//!               endpoint: http://localhost:4318
//! "#;
//! let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default())?;
//! let telemetry = Telemetry::new(config)?;
//! # Ok(())
//! # }
//! ```
//!
//! Or use the builder for more control:
//!
//! ```no_run
//! use apollo_configuration::parse_yaml;
//! use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let yaml = r#"
//!   tracer_provider:
//!     processors:
//!       - batch:
//!           exporter:
//!             otlp_http:
//!               endpoint: http://localhost:4318
//! "#;
//! let config: OpenTelemetryConfig = parse_yaml(yaml, &Default::default())?;
//! let telemetry = Telemetry::builder(config)
//!     .with_global_tracer_provider()
//!     .with_global_meter_provider()
//!     .build()?;
//! # Ok(())
//! # }
//! ```
//!
//! # Feature Flags
//!
//! - `otlp` - Enable OTLP exporters (HTTP and gRPC)
//! - `honeycomb` - Enable [Honeycomb](https://honeycomb.io) exporter
//! - `new-relic` - Enable [New Relic](https://newrelic.com) exporter
//! - `grafana-cloud` - Enable [Grafana Cloud](https://grafana.com/products/cloud/) exporter
//! - `datadog-otlp` - Enable [Datadog OTLP intake](https://docs.datadoghq.com/opentelemetry/) exporter

mod config;
mod error;
mod exporters;
mod processors;
mod providers;
mod telemetry;
mod to_value;
#[cfg(feature = "tower")]
pub mod tower;

pub use config::OpenTelemetryConfig;
pub use error::{InitError, RateLimitProcessorConfigError};
pub use telemetry::{Telemetry, TelemetryBuilder};
pub use to_value::ToValue;
mod macros;
pub use macros::traced;

/// Re-export of the `opentelemetry` crate for use with the tower middleware and macros.
pub use opentelemetry;

/// Private module for macro implementation details.
/// Not part of the public API - may change without notice.
#[doc(hidden)]
pub mod __private {
    pub use opentelemetry;

    pub use crate::macros::span_result::{RecordSpanResult, SpanResultRef};
}
