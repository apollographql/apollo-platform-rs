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
//! use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let config = OpenTelemetryConfig::default();
//! let telemetry = Telemetry::new(config)?;
//! # Ok(())
//! # }
//! ```
//!
//! Or use the builder for more control:
//!
//! ```no_run
//! use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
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

pub(crate) mod config;
mod error;
#[cfg(feature = "otlp")]
pub(crate) mod exporters;
#[cfg(feature = "otlp")]
pub(crate) mod providers;
mod telemetry;

pub use config::OpenTelemetryConfig;
pub use error::InitError;
pub use telemetry::{Telemetry, TelemetryBuilder};
