//! Tests for debug format output (to_debug)

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{ErrorWithFields, ErrorWithRedaction, SimpleError};
use insta::assert_snapshot;

#[test]
fn test_simple_error_debug() {
    let error = SimpleError::Simple;
    let debug = error.to_debug();
    assert_snapshot!(debug, @"Simple");
}

#[test]
fn test_error_with_fields_debug() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/config.toml".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @r#"InvalidPort { port: 8080, config_file: "/etc/config.toml" }"#);
}

#[test]
fn test_password_redaction_debug() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "admin".to_string(),
        password: "secret123".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @r###"AuthFailed { username: "admin", password: ******** }"###);
}

#[test]
fn test_all_redaction_debug() {
    let error = ErrorWithRedaction::InvalidApiKey {
        api_key: "sk-1234567890abcdef".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"InvalidApiKey { api_key: ******************* }");
}

#[test]
fn test_partial_redaction_debug() {
    let error = ErrorWithRedaction::ConnectionFailed {
        url: "https://api.example.com/secret".to_string(),
        ip_address: "192.168.1.100".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"ConnectionFailed { url: ****/secret, ip_address: 192.168.*.* }");
}

#[test]
fn test_card_redaction_debug() {
    let error = ErrorWithRedaction::PaymentFailed {
        card_number: "4111111111111111".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"PaymentFailed { card_number: ************1111 }");
}

#[test]
fn test_first4_redaction_debug() {
    let error = ErrorWithRedaction::InvalidKey {
        api_key: "pk-test-1234567890abcdef".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"InvalidKey { api_key: pk-t*** }");
}

#[test]
fn test_last4_redaction_debug() {
    let error = ErrorWithRedaction::TokenExpired {
        token: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"TokenExpired { token: ********************************VCJ9 }");
}

#[test]
fn test_fixed_redaction_debug() {
    let error = ErrorWithRedaction::SessionInvalid {
        session_id: "sess_1234567890abcdef".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"SessionInvalid { session_id: sess***************** }");
}

#[test]
fn test_skip_redaction_debug() {
    let error = ErrorWithRedaction::DebugInfo {
        sensitive_but_shown: "This should be visible".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @r###"DebugInfo { sensitive_but_shown: "This should be visible" }"###);
}

#[test]
fn test_no_redaction_debug() {
    let error = ErrorWithRedaction::RequestLogged {
        request_id: "req_abc123".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @r###"RequestLogged { request_id: "req_abc123" }"###);
}
