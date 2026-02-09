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
//! # Example
//!
//! ```no_run
//! use apollo_opentelemetry_stdout::{OutputFormat, StdoutSpanExporter};
//! use opentelemetry_sdk::trace::SdkTracerProvider;
//!
//! let exporter = StdoutSpanExporter::new(OutputFormat::Auto);
//! let provider = SdkTracerProvider::builder()
//!     .with_simple_exporter(exporter)
//!     .build();
//! ```

mod format;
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

pub use format::OutputFormat;
pub use writer::SharedWriter;

#[cfg(feature = "traces")]
pub use span::StdoutSpanExporter;

#[cfg(feature = "logs")]
pub use log::StdoutLogExporter;

#[cfg(feature = "metrics")]
pub use metric::StdoutMetricExporter;
