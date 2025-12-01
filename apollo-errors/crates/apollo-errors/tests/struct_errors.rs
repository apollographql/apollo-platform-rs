//! Tests for struct error support

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{AuthStructError, ConfigStructError, SimpleStructError};
use insta::assert_json_snapshot;

// ============================================================================
// Display tests
// ============================================================================

#[test]
fn test_simple_struct_display() {
    let error = SimpleStructError;
    assert_eq!(error.to_string(), "Simple struct error occurred");
}

#[test]
fn test_struct_with_fields_display() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    assert_eq!(
        error.to_string(),
        "Configuration error: invalid port 8080"
    );
}

#[test]
fn test_struct_with_redaction_display() {
    let error = AuthStructError {
        username: "alice".to_string(),
        password: "secret123".to_string(),
    };
    // Password should be redacted
    assert_eq!(
        error.to_string(),
        "Authentication failed for user alice"
    );
}

// ============================================================================
// JSON format tests
// ============================================================================

#[test]
fn test_simple_struct_json() {
    let error = SimpleStructError;
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "STRUCT_TEST_SIMPLE",
      "message": "Simple struct error occurred"
    }
    "#);
}

#[test]
fn test_struct_with_fields_json() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "configPath": "/etc/config.toml",
      "error": "STRUCT_TEST_CONFIG_ERROR",
      "message": "Configuration error: invalid port {port}",
      "port": 8080
    }
    "#);
}

#[test]
fn test_struct_with_redaction_json() {
    let error = AuthStructError {
        username: "alice".to_string(),
        password: "secret123".to_string(),
    };
    let json = error.to_json().unwrap();
    // Password should be redacted with asterisks
    assert_json_snapshot!(json, @r#"
    {
      "error": "STRUCT_TEST_AUTH_FAILED",
      "message": "Authentication failed for user {username}",
      "password": "********",
      "username": "alice"
    }
    "#);
}

// ============================================================================
// GraphQL format tests
// ============================================================================

#[test]
fn test_simple_struct_graphql() {
    let error = SimpleStructError;
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "STRUCT_TEST_SIMPLE"
      },
      "message": "Simple struct error occurred"
    }
    "#);
}

#[test]
fn test_struct_with_fields_graphql() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "STRUCT_TEST_CONFIG_ERROR",
        "configPath": "/etc/config.toml",
        "port": 8080
      },
      "message": "Configuration error: invalid port {port}"
    }
    "#);
}

// ============================================================================
// HTTP status tests
// ============================================================================

#[test]
fn test_simple_struct_default_http_status() {
    let error = SimpleStructError;
    assert_eq!(error.http_status(), 500);
}

#[test]
fn test_struct_custom_http_status() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    assert_eq!(error.http_status(), 400);
}

// ============================================================================
// Text format tests
// ============================================================================

#[test]
fn test_simple_struct_text() {
    let error = SimpleStructError;
    assert_eq!(
        error.to_text(),
        "[STRUCT_TEST_SIMPLE] Simple struct error occurred"
    );
}

#[test]
fn test_struct_with_fields_text() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    assert_eq!(
        error.to_text(),
        "[STRUCT_TEST_CONFIG_ERROR] Configuration error: invalid port {port}"
    );
}

// ============================================================================
// Diagnostic trait tests
// ============================================================================

#[test]
fn test_struct_diagnostic_code() {
    use miette::Diagnostic;

    let error = SimpleStructError;
    let code = error.code().map(|c| c.to_string());
    assert_eq!(code, Some("STRUCT_TEST_SIMPLE".to_string()));
}

#[test]
fn test_struct_diagnostic_help() {
    use miette::Diagnostic;

    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    let help = error.help().map(|h| h.to_string());
    assert_eq!(help, Some("Check your configuration file".to_string()));
}

// ============================================================================
// Debug trait tests
// ============================================================================

#[test]
fn test_simple_struct_debug() {
    let error = SimpleStructError;
    let debug = format!("{:?}", error);
    assert_eq!(debug, "SimpleStructError");
}

#[test]
fn test_struct_with_fields_debug() {
    let error = ConfigStructError {
        port: 8080,
        config_path: "/etc/config.toml".to_string(),
    };
    let debug = format!("{:?}", error);
    assert!(debug.contains("ConfigStructError"));
    assert!(debug.contains("port"));
    assert!(debug.contains("8080"));
}
