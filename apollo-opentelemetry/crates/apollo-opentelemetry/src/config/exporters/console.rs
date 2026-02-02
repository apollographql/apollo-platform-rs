//! Console exporter configuration for debugging.

use apollo_configuration::configuration;

/// Console exporter configuration for debugging purposes.
#[configuration]
pub(crate) struct ConsoleExporterConfig {
    /// Output format.
    pub(crate) format: Option<ConsoleFormat>,

    /// Whether to pretty-print the output.
    pub(crate) pretty_print: Option<bool>,
}

/// Console output format.
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub(crate) enum ConsoleFormat {
    /// JSON format.
    Json,
    /// Human-readable text format.
    Text,
}
