//! Tests for redaction strategies

mod common;

use apollo_errors::Error as ErrorTrait;
use common::ErrorWithRedaction;
use insta::{assert_json_snapshot, assert_snapshot};

#[test]
fn test_redact_password_graphql() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "alice".to_string(),
        password: "super_secret_password".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "AUTH_FAILED",
        "password": "********",
        "username": "alice"
      },
      "message": "Auth failed"
    }
    "#);
}

#[test]
fn test_redact_password_json() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "alice".to_string(),
        password: "super_secret_password".to_string(),
    };
    let json = error.to_json().unwrap();
    assert_json_snapshot!(json, @r#"
    {
      "error": "AUTH_FAILED",
      "message": "Auth failed",
      "password": "********",
      "username": "alice"
    }
    "#);
}

#[test]
fn test_redact_all() {
    let error = ErrorWithRedaction::InvalidApiKey {
        api_key: "sk-1234567890abcdef".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "apiKey": "*******************",
        "code": "AUTH_INVALID_KEY"
      },
      "message": "API key invalid"
    }
    "#);
}

#[test]
fn test_redact_partial_url() {
    let error = ErrorWithRedaction::ConnectionFailed {
        url: "https://api.example.com/v1/users?token=secret".to_string(),
        ip_address: "192.168.1.100".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    // Partial redaction shows path for URLs, first two octets for IPs
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "NETWORK_CONNECTION_FAILED",
        "ipAddress": "192.168.*.*",
        "url": "****/v1/users?token=secret"
      },
      "message": "Connection failed"
    }
    "#);
}

#[test]
fn test_redact_partial_email() {
    let error = ErrorWithRedaction::EmailFailed {
        email: "john.doe@example.com".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    // Partial redaction shows first/last char of local part, full domain
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "EMAIL_DELIVERY_FAILED",
        "email": "j***e@example.com"
      },
      "message": "Email delivery failed"
    }
    "#);
}

#[test]
fn test_redact_skip() {
    let error = ErrorWithRedaction::DebugInfo {
        sensitive_but_shown: "this should be visible".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "DEBUG_INFO",
        "sensitiveButShown": "this should be visible"
      },
      "message": "Debug info"
    }
    "#);
}

#[test]
fn test_redact_card() {
    let error = ErrorWithRedaction::PaymentFailed {
        card_number: "4242424242424242".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "cardNumber": "************4242",
        "code": "PAYMENT_FAILED"
      },
      "message": "Payment failed"
    }
    "#);
}

#[test]
fn test_redact_first4() {
    let error = ErrorWithRedaction::InvalidKey {
        api_key: "sk_live_abc123xyz".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "apiKey": "sk_l***",
        "code": "API_INVALID_KEY"
      },
      "message": "Invalid API key"
    }
    "#);
}

#[test]
fn test_redact_last4() {
    let error = ErrorWithRedaction::TokenExpired {
        token: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "AUTH_TOKEN_EXPIRED",
        "token": "********************************VCJ9"
      },
      "message": "Token expired"
    }
    "#);
}

#[test]
fn test_redact_fixed() {
    let error = ErrorWithRedaction::SessionInvalid {
        session_id: "sess_abc123xyz789".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "AUTH_SESSION_INVALID",
        "sessionId": "sess*************"
      },
      "message": "Session invalid"
    }
    "#);
}

#[test]
fn test_redact_none() {
    let error = ErrorWithRedaction::RequestLogged {
        request_id: "req-12345-abcde".to_string(),
    };
    let graphql = error.to_graphql().unwrap();
    assert_json_snapshot!(graphql, @r#"
    {
      "extensions": {
        "code": "DEBUG_REQUEST_LOGGED",
        "requestId": "req-12345-abcde"
      },
      "message": "Request logged"
    }
    "#);
}

// HTML format tests
#[test]
fn test_redact_password_html() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "alice".to_string(),
        password: "super_secret_password".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">AUTH_FAILED</h3>
    <p class="error-message">Auth failed</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">username:</span> <span class="field-value">alice</span></div>
    <div class="error-field"><span class="field-name">password:</span> <span class="field-value">********</span></div>
    </div>
    </div>
    "###);
}

#[test]
fn test_redact_all_html() {
    let error = ErrorWithRedaction::InvalidApiKey {
        api_key: "sk-1234567890abcdef".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">AUTH_INVALID_KEY</h3>
    <p class="error-message">API key invalid</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">apiKey:</span> <span class="field-value">*******************</span></div>
    </div>
    </div>
    "###);
}

#[test]
fn test_redact_card_html() {
    let error = ErrorWithRedaction::PaymentFailed {
        card_number: "4242424242424242".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">PAYMENT_FAILED</h3>
    <p class="error-message">Payment failed</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">cardNumber:</span> <span class="field-value">************4242</span></div>
    </div>
    </div>
    "###);
}

#[test]
fn test_redact_partial_html() {
    let error = ErrorWithRedaction::ConnectionFailed {
        url: "https://api.example.com/v1/users?token=secret".to_string(),
        ip_address: "192.168.1.100".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">NETWORK_CONNECTION_FAILED</h3>
    <p class="error-message">Connection failed</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">url:</span> <span class="field-value">****/v1/users?token=secret</span></div>
    <div class="error-field"><span class="field-name">ipAddress:</span> <span class="field-value">192.168.*.*</span></div>
    </div>
    </div>
    "###);
}

// Text format tests
#[test]
fn test_redact_password_text() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "alice".to_string(),
        password: "super_secret_password".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[AUTH_FAILED] Auth failed");
}

#[test]
fn test_redact_all_text() {
    let error = ErrorWithRedaction::InvalidApiKey {
        api_key: "sk-1234567890abcdef".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[AUTH_INVALID_KEY] API key invalid");
}

#[test]
fn test_redact_card_text() {
    let error = ErrorWithRedaction::PaymentFailed {
        card_number: "4242424242424242".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[PAYMENT_FAILED] Payment failed");
}

#[test]
fn test_redact_partial_text() {
    let error = ErrorWithRedaction::ConnectionFailed {
        url: "https://api.example.com/v1/users?token=secret".to_string(),
        ip_address: "192.168.1.100".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[NETWORK_CONNECTION_FAILED] Connection failed");
}

#[test]
fn test_redact_first4_text() {
    let error = ErrorWithRedaction::InvalidKey {
        api_key: "sk_live_abc123xyz".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[API_INVALID_KEY] Invalid API key");
}

#[test]
fn test_redact_last4_text() {
    let error = ErrorWithRedaction::TokenExpired {
        token: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9".to_string(),
    };
    let text = error.to_text();
    assert_snapshot!(text, @"[AUTH_TOKEN_EXPIRED] Token expired");
}

// Debug format tests - debug format SHOULD redact (security requirement)
#[test]
fn test_redact_password_debug() {
    let error = ErrorWithRedaction::AuthFailed {
        username: "alice".to_string(),
        password: "super_secret_password".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @r###"AuthFailed { username: "alice", password: ******** }"###);
}

#[test]
fn test_redact_all_debug() {
    let error = ErrorWithRedaction::InvalidApiKey {
        api_key: "sk-1234567890abcdef".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"InvalidApiKey { api_key: ******************* }");
}

#[test]
fn test_redact_card_debug() {
    let error = ErrorWithRedaction::PaymentFailed {
        card_number: "4242424242424242".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"PaymentFailed { card_number: ************4242 }");
}

#[test]
fn test_redact_first4_debug() {
    let error = ErrorWithRedaction::InvalidKey {
        api_key: "sk_live_abc123xyz".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"InvalidKey { api_key: sk_l*** }");
}

#[test]
fn test_redact_last4_debug() {
    let error = ErrorWithRedaction::TokenExpired {
        token: "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9".to_string(),
    };
    let debug = error.to_debug();
    assert_snapshot!(debug, @"TokenExpired { token: ********************************VCJ9 }");
}
