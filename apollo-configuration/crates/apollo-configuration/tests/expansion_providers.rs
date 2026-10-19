use apollo_configuration::expansion::FileVariables;
use apollo_configuration::{ConfigError, ConfigParser, configuration};

#[configuration]
struct Config {
    value: String,
}

fn parse(reference: &str) -> Result<Config, ConfigError> {
    let yaml = serde_json::json!({"value": reference}).to_string();
    ConfigParser::builder()
        .add_variables(FileVariables)
        .build()
        .unwrap()
        .parse_yaml(&yaml)
}

#[test]
fn fallback_does_not_hide_invalid_utf8() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("secret");
    std::fs::write(&file, [0xff]).unwrap();
    assert!(matches!(
        parse(&format!("${{file.{}:-fallback}}", file.display())),
        Err(ConfigError::ExpansionError(_))
    ));
}

#[test]
fn fallback_does_not_hide_unreadable_file() {
    let directory = tempfile::tempdir().unwrap();
    assert!(matches!(
        parse(&format!(
            "${{file.{}:-fallback}}",
            directory.path().display()
        )),
        Err(ConfigError::ExpansionError(_))
    ));
}

#[test]
fn fallback_does_not_hide_unknown_kind() {
    assert!(matches!(
        parse("${unknown.VALUE:-fallback}"),
        Err(ConfigError::ExpansionError(_))
    ));
}

#[test]
fn missing_file_uses_fallback() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing");
    let config = parse(&format!("${{file.{}:-fallback}}", missing.display())).unwrap();
    assert_eq!(config.value, "fallback");
}

mod common;
use apollo_configuration::expansion::{LookupError, VariableProvider};
use apollo_configuration::provenance::Injection;
use common::print_miette;

#[test]
fn files_remove_only_one_line_ending() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("value");
    for (contents, expected) in [
        ("", ""),
        ("42\r\n", "42"),
        ("42\n\n", "42\n"),
        ("42\r\n\r\n", "42\r\n"),
        ("42\r", "42\r"),
        (" 42 ", " 42 "),
    ] {
        std::fs::write(&file, contents).unwrap();
        let config = parse(&format!("${{file.{}:-fallback}}", file.display())).unwrap();
        assert_eq!(config.value, expected, "contents: {contents:?}");
    }
}

struct Custom(Result<String, LookupError>);
impl VariableProvider for Custom {
    fn get(&self, reference: &str) -> Result<String, LookupError> {
        assert_eq!(reference, "custom.VALUE");
        self.0.clone()
    }
}
struct Unexpected;
impl VariableProvider for Unexpected {
    fn get(&self, _: &str) -> Result<String, LookupError> {
        panic!("lookup must stop at the first provider that recognizes the kind")
    }
}

#[test]
fn first_recognizing_provider_owns_the_result() {
    for (result, expected) in [
        (Ok("custom value".into()), Some("custom value")),
        (Err(LookupError::NotPresent), Some("fallback")),
        (Err(LookupError::NotUnicode), None),
        (Err(LookupError::Other("unavailable".into())), None),
    ] {
        let config = ConfigParser::<Config>::builder()
            .add_variables(FileVariables)
            .add_variables(Custom(result))
            .add_variables(Unexpected)
            .build()
            .unwrap()
            .parse_yaml("value: ${custom.VALUE:-fallback}");
        match expected {
            Some(value) => assert_eq!(config.unwrap().value, value),
            None => assert!(matches!(config, Err(ConfigError::ExpansionError(_)))),
        }
    }
}

#[configuration]
struct NumberConfig {
    value: u32,
}

#[test]
fn file_values_are_coerced_using_the_schema() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("number");
    std::fs::write(&file, "42\r\n").unwrap();
    let yaml = serde_json::json!({"value": format!("${{file.{}}}", file.display())}).to_string();
    let config: NumberConfig = ConfigParser::builder()
        .add_variables(FileVariables)
        .build()
        .unwrap()
        .parse_yaml(&yaml)
        .unwrap();
    assert_eq!(config.value, 42);
}

#[configuration]
struct SecretConfig {
    value: apollo_redaction::Redacted<u32>,
}

#[test]
fn injected_file_errors_keep_provenance_and_hide_contents() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("secret");
    let secret = "private-value-never-in-diagnostics";
    std::fs::write(&file, secret).unwrap();
    let error = ConfigParser::<SecretConfig>::builder()
        .add_variables(FileVariables)
        .inject([Injection::cli_flag(
            &["value"],
            serde_json::json!(format!("${{file.{}}}", file.display())),
            "--value",
        )])
        .build()
        .unwrap()
        .parse_yaml("{}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(report.contains("--value"), "{report}");
    assert!(!report.contains(secret), "{report}");
}

#[test]
fn bare_references_suggest_a_configured_kind() {
    let error = parse("${VALUE}").unwrap_err();
    let report = print_miette(&error);
    assert!(report.contains("${kind.NAME}"), "{report}");
    assert!(!report.contains("env.NAME"), "{report}");
    let error = ConfigParser::<Config>::builder()
        .add_variables(FileVariables)
        .inject([Injection::cli_flag(
            &["value"],
            serde_json::json!("${VALUE}"),
            "--value",
        )])
        .build()
        .unwrap()
        .parse_yaml("{}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(report.contains("${kind.NAME}"), "{report}");
    assert!(report.contains("--value"), "{report}");
}
