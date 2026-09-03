//! Helpers shared by this crate's integration tests.

use apollo_configuration::ConfigError;
use apollo_configuration::Configuration;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use miette::EyreContext as _;

/// Parse `yaml` with `${env.NAME}` references resolved from `vars` rather than from the process
/// environment.
///
/// Tests in one binary share a process, and `std::env::set_var` is `unsafe` precisely because it
/// races any concurrent read -- which is what every other test doing its own expansion is doing.
/// A per-call variable map has no such reach.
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
    ParseYamlOptions::default()
        .variables(MapVariables(map))
        .parse(yaml)
}

/// Renders a diagnostic the way `miette`'s default reporter would print it to a terminal,
/// without ANSI color codes, so the output is stable in a snapshot or assertion.
#[allow(dead_code)]
pub fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
    struct F<'a>(&'a dyn miette::Diagnostic);
    impl std::fmt::Display for F<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            miette::MietteHandlerOpts::new()
                .color(false)
                .build()
                .debug(self.0, f)
        }
    }
    F(diagnostic).to_string()
}
