use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Regex;
use serde::{Deserialize, Serialize};

#[configuration]
struct RegexConfig {
    #[config(required)]
    pattern: Regex,
}

#[test]
fn regex_parses() {
    let config: RegexConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"pattern: "^[a-z]+$""#)
        .unwrap();
    assert!(config.pattern.is_match("hello"));
    assert!(!config.pattern.is_match("Hello123"));
}

#[test]
fn regex_error_message() {
    let result = ConfigParser::<RegexConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"pattern: "[badpattern""#);
    let err = result.expect_err("should reject invalid regex");
    let report = format!("{err}");
    // Document regex errors preserve the compilation failure details.
    assert!(
        report.contains("unclosed character class"),
        "expected the real regex diagnostic, got:\n{report}"
    );
}

#[derive(Debug, Deserialize, Serialize)]
struct SerializableRegexConfig {
    pattern: Regex,
}

#[test]
fn regex_serializes() {
    let config: SerializableRegexConfig = yaml_serde::from_str(r#"pattern: "^[a-z]+$""#).unwrap();
    let yaml = yaml_serde::to_string(&config).unwrap();
    insta::assert_snapshot!(yaml, @"pattern: ^[a-z]+$");
}
