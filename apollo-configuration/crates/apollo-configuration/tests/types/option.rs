use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;

#[configuration]
struct OptionConfig {
    endpoint: Option<Url>,
}

#[test]
fn option_some_parses() {
    let config: OptionConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("endpoint: https://example.com")
        .unwrap();

    assert_eq!(
        config.endpoint.as_ref().unwrap().as_str(),
        "https://example.com/"
    );
}

#[test]
fn option_none_parses() {
    let config: OptionConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("{}")
        .unwrap();
    assert!(config.endpoint.is_none());
}

#[test]
fn option_explicit_null_parses() {
    let config: OptionConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("endpoint: null")
        .unwrap();
    assert!(config.endpoint.is_none());
}

#[test]
fn option_value_error_propagates() {
    let result = ConfigParser::<OptionConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml("endpoint: '://invalid'");
    let err = result.expect_err("should fail to parse invalid URL");
    assert_eq!(
        format!("{err}"),
        "failed to parse value: relative URL without a base"
    );
}
