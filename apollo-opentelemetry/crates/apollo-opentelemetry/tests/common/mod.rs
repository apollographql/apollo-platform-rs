// Not every symbol in this shared module is used in every integration test binary.
#![allow(dead_code, unused_imports)]

mod otlp_receiver;

use std::collections::HashMap;

use apollo_configuration::ConfigParser;
use apollo_configuration::expansion::MapVariables;
use apollo_opentelemetry::OpenTelemetryConfig;

pub use otlp_receiver::{CapturedOtlpSpan, MockOtlpReceiver};

/// Parses an `OpenTelemetryConfig` from YAML, substituting `vars` for `${env.VAR}` placeholders.
pub fn parse_config_with_vars(yaml: &str, vars: &[(&str, &str)]) -> OpenTelemetryConfig {
    let variables = vars
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect::<HashMap<_, _>>();
    ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()
        .expect("valid schema")
        .parse_yaml(yaml)
        .expect("valid config")
}
