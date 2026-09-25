use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;

#[configuration]
struct VecConfig {
    #[config(required)]
    urls: Vec<Url>,
}

#[test]
fn vec_parses() {
    let config: VecConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        urls:
          - "https://example.com"
          - "https://api.example.com"
        "#,
        )
        .unwrap();

    assert_eq!(config.urls.len(), 2);
    assert_eq!(config.urls[0].as_str(), "https://example.com/");
    assert_eq!(config.urls[1].as_str(), "https://api.example.com/");
}

#[test]
fn vec_empty_parses() {
    let config: VecConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("urls: []")
        .unwrap();
    assert!(config.urls.is_empty());
}

#[test]
fn vec_element_error_message() {
    let result = ConfigParser::<VecConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        urls:
          - "https://example.com"
          - "://invalid"
        "#,
        );
    let err = result.expect_err("should fail to parse invalid URL");
    assert_eq!(
        format!("{err}"),
        "failed to parse value: relative URL without a base"
    );
}
