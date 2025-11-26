//! Tests for diagnostic code generation

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{ErrorWithFields, PrefixedError, SimpleError};
use insta::assert_json_snapshot;

#[test]
fn test_simple_code_conversion() {
    // test::simple -> TEST_SIMPLE
    let error = SimpleError::Simple;
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "TEST_SIMPLE",
      "message": "Something went wrong"
    }
    "#);
}

#[test]
fn test_nested_code_conversion() {
    // config::invalid_port -> CONFIG_INVALID_PORT
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: String::new(),
    };
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "configFile": "",
      "error": "CONFIG_INVALID_PORT",
      "message": "Invalid port",
      "port": 8080
    }
    "#);
}

#[test]
fn test_code_prefix() {
    // APOLLO prefix + graph::validation_failed -> APOLLO_GRAPH_VALIDATION_FAILED
    let error = PrefixedError::ValidationFailed;
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "APOLLO_GRAPH_VALIDATION_FAILED",
      "message": "Graph validation failed"
    }
    "#);
}

#[test]
fn test_code_prefix_schema() {
    // APOLLO prefix + schema::error -> APOLLO_SCHEMA_ERROR
    let error = PrefixedError::SchemaError;
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "APOLLO_SCHEMA_ERROR",
      "message": "Schema error"
    }
    "#);
}

#[test]
fn test_code_in_graphql_extensions() {
    let error = SimpleError::Simple;
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "TEST_SIMPLE"
      },
      "message": "Something went wrong"
    }
    "#);
}
