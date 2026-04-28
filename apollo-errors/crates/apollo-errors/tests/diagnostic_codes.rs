//! Tests for diagnostic code format
use apollo_errors::FormatConfig;

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{ErrorWithFields, SimpleError};
use insta::assert_json_snapshot;

#[test]
fn test_simple_code_format() {
    // Error codes use namespace::area::code format
    let error = SimpleError::Simple;
    let json = error.to_json(&FormatConfig::default()).unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "errors::simple",
      "message": "Something went wrong"
    }
    "#);
}

#[test]
fn test_nested_code_format() {
    // Error codes use namespace::area::code format
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: String::new(),
    };
    let json = error.to_json(&FormatConfig::default()).unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "config_file": "",
      "error": "config::invalid_port",
      "message": "Invalid port",
      "port": 8080
    }
    "#);
}

#[test]
fn test_code_in_graphql_extensions() {
    let error = SimpleError::Simple;
    let graphql = error.to_graphql(&FormatConfig::default()).unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "errors::simple"
      },
      "message": "Something went wrong"
    }
    "#);
}

#[test]
fn test_code_case_screaming_snake_in_graphql() {
    use apollo_errors::private::CodeCase;
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: String::new(),
    };
    let config = FormatConfig {
        code_case: CodeCase::ScreamingSnakeCase,
        ..FormatConfig::default()
    };
    let graphql = error.to_graphql(&config).unwrap();
    assert_eq!(
        graphql["extensions"]["code"].as_str().unwrap(),
        "CONFIG_INVALID_PORT"
    );
}

#[test]
fn test_code_case_camel_in_text() {
    use apollo_errors::private::CodeCase;
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: String::new(),
    };
    let config = FormatConfig {
        code_case: CodeCase::CamelCase,
        ..FormatConfig::default()
    };
    let text = error.to_text(&config);
    assert_eq!(text, "[configInvalidPort] Invalid port");
}

#[test]
fn test_code_case_pascal_in_json() {
    use apollo_errors::private::CodeCase;
    let error = SimpleError::Simple;
    let config = FormatConfig {
        code_case: CodeCase::PascalCase,
        ..FormatConfig::default()
    };
    let json = error.to_json(&config).unwrap();
    assert_eq!(json["error"].as_str().unwrap(), "ErrorsSimple");
}
