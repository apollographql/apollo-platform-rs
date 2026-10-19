//! Helpers shared by this crate's integration tests.

use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::expansion::MapVariables;
use miette::EyreContext as _;

/// Parse YAML using the supplied variables.
// A local variable map keeps parallel tests independent of the process environment.
// Each integration test binary gets its own copy of this module and uses only part of it.
#[allow(dead_code)]
pub fn parse_config_with_vars<T: Configuration>(
    yaml: &str,
    vars: &[(&str, &str)],
) -> Result<T, ConfigError> {
    let map = vars
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect();
    ConfigParser::builder()
        .add_variables(MapVariables(map))
        .build()?
        .parse_yaml(yaml)
}

/// Render a diagnostic without ANSI color codes and line wrapping for assertions and snapshots.
#[allow(dead_code)]
pub fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
    struct F<'a>(&'a dyn miette::Diagnostic);
    impl std::fmt::Display for F<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            miette::MietteHandlerOpts::new()
                .color(false)
                .wrap_lines(false)
                .build()
                .debug(self.0, f)
        }
    }
    F(diagnostic).to_string()
}
