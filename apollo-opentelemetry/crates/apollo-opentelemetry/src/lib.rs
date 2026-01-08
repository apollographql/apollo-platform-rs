//! Unified telemetry for Apollo platform.
//!
//! Provides the three pillars of observability:
//! - **Logs** - Structured logging via the `log` crate
//! - **Metrics** - Quantitative measurements via OpenTelemetry metrics
//! - **Traces** - Distributed tracing via OpenTelemetry traces

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod config;
pub mod error;
pub(crate) mod exporters;
mod macros;
pub mod processors;
mod providers;
mod telemetry;

// Re-export config types at crate root for convenience.
pub use config::OpenTelemetryConfig;

// Re-export error types at crate root for convenience.
pub use error::{ConfigError, ExportError, InitError, ShutdownError};

// Re-export the main Telemetry struct and builder.
pub use telemetry::{Telemetry, TelemetryBuilder};

// Re-export the traced proc macro.
pub use apollo_opentelemetry_macros::traced;

/// Private module for macro implementation details.
/// Not part of the public API - may change without notice.
#[doc(hidden)]
pub mod __private {
    pub use opentelemetry;
}
