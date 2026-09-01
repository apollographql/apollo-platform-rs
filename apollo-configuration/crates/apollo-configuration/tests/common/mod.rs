//! Helpers shared by this crate's integration tests.

use apollo_configuration::ConfigError;
use apollo_configuration::Configuration;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;

/// Parse `yaml` with `${env.NAME}` references resolved from `vars` rather than from the process
/// environment.
///
/// Tests in one binary share a process, and `std::env::set_var` is `unsafe` precisely because it
/// races any concurrent read -- which is what every other test doing its own expansion is doing.
/// A per-call variable map has no such reach.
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
