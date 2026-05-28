use std::collections::HashMap;

use apollo_configuration::{ConfigError, ParseYamlOptions, expansion::MapVariables};
use apollo_healthcheck::config::HealthEndpointsConfig;

/// Parse a `HealthEndpointsConfig` from YAML, substituting `vars` for `${env.VAR}` placeholders.
pub fn parse_config_with_vars(
    yaml: &str,
    vars: &[(&str, &str)],
) -> Result<HealthEndpointsConfig, ConfigError> {
    let map = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect::<HashMap<_, _>>();
    let options = ParseYamlOptions::default().variables(MapVariables(map));
    options.parse(yaml)
}
