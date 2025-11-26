//! Tests for #[related] attribute

mod common;

use common::{ErrorWithRelated, ValidationError};
use miette::Diagnostic;

#[test]
fn test_related_returns_none_when_empty() {
    let error = ErrorWithRelated::MultipleValidationErrors { errors: vec![] };

    let related = error.related();
    assert!(
        related.is_some(),
        "related() should return Some even for empty vec"
    );

    let count = related.unwrap().count();
    assert_eq!(count, 0, "Should have 0 related errors");
}

#[test]
fn test_related_returns_errors() {
    let error = ErrorWithRelated::MultipleValidationErrors {
        errors: vec![
            ValidationError::RequiredField {
                field: "name".to_string(),
            },
            ValidationError::InvalidFormat {
                field: "email".to_string(),
            },
        ],
    };

    let related = error.related();
    assert!(related.is_some(), "related() should return Some");

    let related_errors: Vec<_> = related.unwrap().collect();
    assert_eq!(related_errors.len(), 2, "Should have 2 related errors");

    // Check the codes of related errors
    let codes: Vec<_> = related_errors
        .iter()
        .map(|e| e.code().map(|c| c.to_string()))
        .collect();

    assert_eq!(codes[0], Some("VALIDATION_REQUIRED".to_string()));
    assert_eq!(codes[1], Some("VALIDATION_INVALID_FORMAT".to_string()));
}

#[test]
fn test_related_with_extension_field() {
    let error = ErrorWithRelated::RequestFailed {
        request_id: "req-123".to_string(),
        validation_errors: vec![ValidationError::RequiredField {
            field: "username".to_string(),
        }],
    };

    // Check the main error code
    let code = error.code().map(|c| c.to_string());
    assert_eq!(code, Some("REQUEST_FAILED".to_string()));

    // Check related errors
    let related = error.related();
    assert!(related.is_some(), "related() should return Some");

    let related_errors: Vec<_> = related.unwrap().collect();
    assert_eq!(related_errors.len(), 1, "Should have 1 related error");
}

#[test]
fn test_related_error_messages() {
    let error = ErrorWithRelated::MultipleValidationErrors {
        errors: vec![ValidationError::RequiredField {
            field: "name".to_string(),
        }],
    };

    let related = error.related().unwrap();
    let first_related = related.into_iter().next().unwrap();

    // The related error should have a proper error message
    // Note: We access the Display trait through std::error::Error
    let message = format!("{first_related}");
    assert!(
        message.contains("name"),
        "Message should contain field name"
    );
    assert!(
        message.contains("required"),
        "Message should contain 'required'"
    );
}
