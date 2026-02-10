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

impl ConsoleExporterConfig {
    /// Convert console config to stdout exporter output format.
    #[cfg(feature = "stdout")]
    pub(crate) fn output_format(&self) -> apollo_opentelemetry_stdout::__private::OutputFormat {
        use apollo_opentelemetry_stdout::__private::OutputFormat;
        match self.format {
            Some(ConsoleFormat::Json) => OutputFormat::Json,
            Some(ConsoleFormat::Text) => OutputFormat::Pretty,
            None => {
                if self.pretty_print == Some(true) {
                    OutputFormat::Pretty
                } else {
                    OutputFormat::Auto
                }
            }
        }
    }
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

#[cfg(all(test, feature = "stdout"))]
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

        assert!(!config.tracer_provider.processors.is_empty());
    }
}
