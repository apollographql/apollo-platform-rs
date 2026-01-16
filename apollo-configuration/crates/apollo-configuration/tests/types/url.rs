use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::Url;

#[configuration]
struct UrlConfig {
    #[config(required)]
    endpoint: Url,
}

#[test]
fn url_parses() {
    let config: UrlConfig =
        parse_yaml("endpoint: https://example.com/api", &Default::default()).unwrap();
    assert_eq!(config.endpoint.host_str(), Some("example.com"));
    assert_eq!(config.endpoint.path(), "/api");
}

#[test]
fn url_error_includes_value() {
    let result = parse_yaml::<UrlConfig>("endpoint: \"://badurl\"", &Default::default());
    let err = result.expect_err("should fail to parse invalid URL");
    assert_eq!(
        format!("{err}"),
        "invalid URL '://badurl': relative URL without a base"
    );
}
