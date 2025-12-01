//! Tests for transparent variant support

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{InnerError, TransparentWrapperError};
use insta::assert_json_snapshot;

// ============================================================================
// Display trait tests
// ============================================================================

#[test]
fn test_transparent_display_forwards_to_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    assert_eq!(error.to_string(), "Database connection failed");
}

#[test]
fn test_transparent_display_with_fields() {
    let error = TransparentWrapperError::Inner(InnerError::NetworkTimeout { timeout_ms: 5000 });
    assert_eq!(error.to_string(), "Network timeout after 5000ms");
}

// ============================================================================
// Error::source tests
// ============================================================================

#[test]
fn test_transparent_source_returns_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    let source = std::error::Error::source(&error);
    assert!(source.is_some());
    assert_eq!(source.unwrap().to_string(), "Database connection failed");
}

// ============================================================================
// JSON format tests
// ============================================================================

#[test]
fn test_transparent_json_forwards_to_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "DB_CONNECTION_FAILED",
      "message": "Database connection failed"
    }
    "#);
}

#[test]
fn test_transparent_json_with_extension_fields() {
    let error = TransparentWrapperError::Inner(InnerError::NetworkTimeout { timeout_ms: 5000 });
    let json = error.to_json().unwrap();
    // Note: JSON uses the raw message template, fields are provided separately
    assert_json_snapshot!(json, @r#"
    {
      "error": "NETWORK_TIMEOUT",
      "message": "Network timeout after {timeout_ms}ms",
      "timeoutMs": 5000
    }
    "#);
}

// ============================================================================
// GraphQL format tests
// ============================================================================

#[test]
fn test_transparent_graphql_forwards_to_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "DB_CONNECTION_FAILED"
      },
      "message": "Database connection failed"
    }
    "#);
}

#[test]
fn test_transparent_graphql_with_extension_fields() {
    let error = TransparentWrapperError::Inner(InnerError::NetworkTimeout { timeout_ms: 3000 });
    let graphql = error.to_graphql().unwrap();
    // Note: GraphQL uses the raw message template, fields are in extensions
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "NETWORK_TIMEOUT",
        "timeoutMs": 3000
      },
      "message": "Network timeout after {timeout_ms}ms"
    }
    "#);
}

// ============================================================================
// HTTP status tests
// ============================================================================

#[test]
fn test_transparent_http_status_forwards_to_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    assert_eq!(error.http_status(), 503);
}

#[test]
fn test_transparent_http_status_with_different_status() {
    let error = TransparentWrapperError::Inner(InnerError::NetworkTimeout { timeout_ms: 1000 });
    assert_eq!(error.http_status(), 504);
}

// ============================================================================
// Text format tests
// ============================================================================

#[test]
fn test_transparent_text_forwards_to_inner() {
    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    assert_eq!(
        error.to_text(),
        "[DB_CONNECTION_FAILED] Database connection failed"
    );
}

// ============================================================================
// Diagnostic trait tests
// ============================================================================

#[test]
fn test_transparent_diagnostic_code_forwards_to_inner() {
    use miette::Diagnostic;

    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    let code = error.code().map(|c| c.to_string());
    assert_eq!(code, Some("DB_CONNECTION_FAILED".to_string()));
}

#[test]
fn test_transparent_diagnostic_help_forwards_to_inner() {
    use miette::Diagnostic;

    let error = TransparentWrapperError::Inner(InnerError::DatabaseError);
    let help = error.help().map(|h| h.to_string());
    assert_eq!(help, Some("Check your database credentials".to_string()));
}

// ============================================================================
// Regular variant still works
// ============================================================================

#[test]
fn test_regular_variant_in_mixed_enum_still_works() {
    let error = TransparentWrapperError::ApplicationError;
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "APP_ERROR",
      "message": "Application error"
    }
    "#);
}
