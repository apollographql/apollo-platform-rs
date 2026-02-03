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

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_console_exporter() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                tracer_provider:
                  processors:
                    - simple:
                        exporter:
                          console:
                            pretty_print: true
            "},
            &Default::default(),
        )
        .unwrap();

        let provider = config.tracer_provider.unwrap();
        assert!(!provider.processors.is_empty());
    }
}
