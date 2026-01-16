use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::Regex;

#[configuration]
struct RegexConfig {
    #[config(required)]
    pattern: Regex,
}

#[test]
fn regex_parses() {
    let config: RegexConfig = parse_yaml(r#"pattern: "^[a-z]+$""#, &Default::default()).unwrap();
    assert!(config.pattern.is_match("hello"));
    assert!(!config.pattern.is_match("Hello123"));
}

#[test]
fn regex_error_includes_value() {
    let result = parse_yaml::<RegexConfig>(r#"pattern: "[badpattern""#, &Default::default());
    let err = result.expect_err("should reject invalid regex");
    assert_eq!(
        format!("{err}"),
        "invalid regex pattern '[badpattern': regex parse error:\n    [badpattern\n    ^\nerror: unclosed character class"
    );
}
