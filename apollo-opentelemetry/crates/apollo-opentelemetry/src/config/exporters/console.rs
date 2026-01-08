//! Console/stdout exporter configuration.

use apollo_configuration::configuration;

/// Console exporter configuration.
///
/// Outputs telemetry data to stdout for debugging and development.
#[configuration]
pub struct ConsoleExporterConfig {
    /// Whether to pretty-print the output.
    #[config(default = true)]
    pub pretty_print: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default() {
        let yaml = r#"{}"#;
        let config: ConsoleExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.pretty_print);
    }

    #[test]
    fn parses_pretty_print_disabled() {
        let yaml = r#"
pretty_print: false
"#;
        let config: ConsoleExporterConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(!config.pretty_print);
    }
}
