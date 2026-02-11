//! Stdout support for the `apollo-opentelemetry` crate.
//! See `apollo-opentelemetry` crate for documentation.
#![doc(hidden)]
#![forbid(unsafe_code)]

//! Stdout exporters for OpenTelemetry.
//!
//! This crate provides exporters that write telemetry data to stdout in either
//! human-readable pretty format or OTLP-compliant JSON format.
//!
//! # Output Formats
//!
//! - **Pretty**: Human-readable colored output, respects `NO_COLOR` env var
//! - **Json**: Full OTLP JSON (JSON Lines format, one object per line)
//! - **Auto**: Detects TTY - pretty if interactive terminal, JSON otherwise (default)
//!
//! This crate is internally used by the `apollo-opentelemetry` crate and should not be used directly.

mod format;
#[cfg(test)]
pub(crate) mod test_utils;
mod writer;

#[cfg(any(feature = "traces", feature = "logs", feature = "metrics"))]
mod pretty;

#[cfg(feature = "traces")]
mod span;

#[cfg(feature = "logs")]
mod log;
#[cfg(feature = "logs")]
#[path = "pretty/log.rs"]
mod pretty_log;

#[cfg(feature = "metrics")]
mod metric;
#[cfg(feature = "metrics")]
#[path = "pretty/metric.rs"]
mod pretty_metric;

/// Internal module for sibling crates. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::format::{OutputFormat, should_use_color_stderr, should_use_color_stdout};
    pub use crate::writer::SharedWriter;

    #[cfg(feature = "traces")]
    pub use crate::span::StdoutSpanExporter;

    #[cfg(feature = "logs")]
    pub use crate::log::StdoutLogExporter;

    #[cfg(feature = "metrics")]
    pub use crate::metric::StdoutMetricExporter;
}
