// Not every helper is used in every test binary — suppress dead-code warnings
// for this shared module.
#![allow(dead_code)]

use std::collections::HashMap;

use apollo_configuration::{ConfigError, ParseYamlOptions, expansion::MapVariables, parse_yaml};
use apollo_healthcheck::config::HealthEndpointsConfig;
use bytes::Bytes;
use http::Request;
use http_body_util::{BodyExt as _, Empty, Full};
use serde_json::Value;

pub fn default_config() -> HealthEndpointsConfig {
    parse_yaml("{}", &Default::default()).unwrap()
}

pub fn req(uri: &str) -> Request<Empty<Bytes>> {
    Request::builder().uri(uri).body(Empty::new()).unwrap()
}

pub async fn body_json(resp: http::Response<Full<Bytes>>) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

/// Parse a `HealthEndpointsConfig` from YAML, substituting `vars` for `${env.VAR}` placeholders.
pub fn parse_config_with_vars(
    yaml: &str,
    vars: &[(&str, &str)],
) -> Result<HealthEndpointsConfig, ConfigError> {
    let map = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect::<HashMap<_, _>>();
    let options = ParseYamlOptions::builder()
        .add_variables(MapVariables(map))
        .build();
    options.parse(yaml)
}
