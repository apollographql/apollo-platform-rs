//! Helpers shared by this crate's integration tests.

// Each test binary uses only some of these helpers.
#![allow(dead_code)]

use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::expansion::MapVariables;
use std::collections::HashMap;

/// Render a diagnostic without ANSI color codes and line wrapping for snapshots.
pub fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
    struct Report<'a>(&'a dyn miette::Diagnostic);
    impl std::fmt::Display for Report<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            use miette::ReportHandler as _;
            miette::MietteHandlerOpts::new()
                .color(false)
                .wrap_lines(false)
                .build()
                .debug(self.0, f)
        }
    }
    Report(diagnostic).to_string()
}

/// Parse a configuration from YAML, substituting `vars` for `${env.NAME}` placeholders.
pub fn parse_config_with_vars<T: Configuration>(
    yaml: &str,
    vars: &[(&str, &str)],
) -> Result<T, ConfigError> {
    let vars = vars
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect::<HashMap<_, _>>();
    ConfigParser::<T>::builder()
        .add_variables(MapVariables(vars))
        .build()?
        .parse_yaml(yaml)
}
