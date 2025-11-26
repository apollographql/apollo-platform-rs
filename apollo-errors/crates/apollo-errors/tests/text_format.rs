//! Tests for plain text format output (to_text)

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{ErrorWithFields, PrefixedError, SimpleError};
use insta::assert_snapshot;

#[test]
fn test_simple_error_text() {
    let error = SimpleError::Simple;
    let text = error.to_text();
    assert_snapshot!(text, @"[TEST_SIMPLE] Something went wrong");
}

#[test]
fn test_another_error_text() {
    let error = SimpleError::Another;
    let text = error.to_text();
    assert_snapshot!(text, @"[TEST_ANOTHER] Another error occurred");
}

#[test]
fn test_error_with_fields_text() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[CONFIG_INVALID_PORT] Invalid port");
}

#[test]
fn test_prefixed_error_text() {
    let error = PrefixedError::ValidationFailed;
    let text = error.to_text();
    assert_snapshot!(text, @"[APOLLO_GRAPH_VALIDATION_FAILED] Graph validation failed");
}

#[test]
fn test_prefixed_schema_error_text() {
    let error = PrefixedError::SchemaError;
    let text = error.to_text();
    assert_snapshot!(text, @"[APOLLO_SCHEMA_ERROR] Schema error");
}
