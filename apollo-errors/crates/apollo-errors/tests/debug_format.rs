//! Tests for debug format output (to_debug)

mod common;

use apollo_errors::{CodeCase, Error as ErrorTrait, FieldCase, FormatConfig};
use common::{ErrorWithFields, ErrorWithRenamedField, SimpleError};
use insta::assert_snapshot;

#[test]
fn test_simple_error_debug() {
    let error = SimpleError::Simple;
    let debug = error.to_debug(&FormatConfig::default());
    assert_snapshot!(debug, @"Simple");
}

#[test]
fn test_error_with_fields_debug() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let debug = error.to_debug(&FormatConfig::default());
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, config_file: "/etc/config.toml" }"#);
}

#[test]
fn test_field_case_kebab_code_case_screaming_snake_debug() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let config = FormatConfig {
        field_case: FieldCase::KebabCase,
        code_case: CodeCase::ScreamingSnakeCase,
    };
    let debug = error.to_debug(&config);
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, config-file: "/etc/config.toml" }"#);
}

#[test]
fn test_field_case_screaming_snake_code_case_default_debug() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let config = FormatConfig {
        code_case: CodeCase::ScreamingSnakeCase,
        ..FormatConfig::default()
    };
    let debug = error.to_debug(&config);
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, CONFIG_FILE: "/etc/config.toml" }"#);
}

#[test]
fn test_default_field_case_code_case_default_debug() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let config = FormatConfig {
        code_case: CodeCase::ScreamingSnakeCase,
        ..FormatConfig::default()
    };
    let debug = error.to_debug(&config);
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, config_file: "/etc/config.toml" }"#);
}

#[test]
fn test_renamed_field_pascal_case_screaming_snake_code_debug() {
    let error = ErrorWithRenamedField::WithRename {
        my_field: "value".to_string(),
    };
    let config = FormatConfig {
        field_case: FieldCase::PascalCase,
        code_case: CodeCase::ScreamingSnakeCase,
    };
    let debug = error.to_debug(&config);
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, ConfigFile: "/etc/config.toml" }"#);
}
