//! Tests for error catalog functionality

mod common;

use apollo_errors::{error_catalog, error_metadata};
use insta::assert_json_snapshot;

/// Helper to find an error type by name in the catalog
fn find_error_by_name<'a>(
    errors: &'a [serde_json::Value],
    name: &str,
) -> Option<&'a serde_json::Value> {
    errors
        .iter()
        .find(|e| e.get("typeName").and_then(|v| v.as_str()) == Some(name))
}

#[test]
fn test_simple_error_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let simple_error = find_error_by_name(errors, "SimpleError").unwrap();

    assert_json_snapshot!(simple_error, @r#"
    {
      "typeName": "SimpleError",
      "variants": [
        {
          "code": "TEST_SIMPLE",
          "fields": [],
          "httpStatus": 500,
          "message": "Something went wrong",
          "name": "Simple"
        },
        {
          "code": "TEST_ANOTHER",
          "fields": [],
          "httpStatus": 500,
          "message": "Another error occurred",
          "name": "Another"
        }
      ]
    }
    "#);
}

#[test]
fn test_error_with_fields_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let error_with_fields = find_error_by_name(errors, "ErrorWithFields").unwrap();

    assert_json_snapshot!(error_with_fields, @r#"
    {
      "typeName": "ErrorWithFields",
      "variants": [
        {
          "code": "CONFIG_INVALID_PORT",
          "fields": [
            {
              "isExtension": true,
              "outputName": "port",
              "redaction": "none",
              "rustName": "port",
              "ty": "u16"
            },
            {
              "isExtension": true,
              "outputName": "configFile",
              "redaction": "none",
              "rustName": "config_file",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Invalid port",
          "name": "InvalidPort"
        },
        {
          "code": "CONFIG_MISSING",
          "fields": [
            {
              "isExtension": true,
              "outputName": "expectedPath",
              "redaction": "none",
              "rustName": "expected_path",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Missing configuration",
          "name": "MissingConfig"
        }
      ]
    }
    "#);
}

#[test]
fn test_error_with_redaction_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let error_with_redaction = find_error_by_name(errors, "ErrorWithRedaction").unwrap();

    assert_json_snapshot!(error_with_redaction, @r###"
    {
      "typeName": "ErrorWithRedaction",
      "variants": [
        {
          "code": "AUTH_FAILED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "username",
              "redaction": "none",
              "rustName": "username",
              "ty": "String"
            },
            {
              "isExtension": true,
              "outputName": "password",
              "redaction": "password",
              "rustName": "password",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Auth failed",
          "name": "AuthFailed"
        },
        {
          "code": "AUTH_INVALID_KEY",
          "fields": [
            {
              "isExtension": true,
              "outputName": "apiKey",
              "redaction": "full",
              "rustName": "api_key",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "API key invalid",
          "name": "InvalidApiKey"
        },
        {
          "code": "NETWORK_CONNECTION_FAILED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "url",
              "redaction": "url",
              "rustName": "url",
              "ty": "String"
            },
            {
              "isExtension": true,
              "outputName": "ipAddress",
              "redaction": "ip",
              "rustName": "ip_address",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Connection failed",
          "name": "ConnectionFailed"
        },
        {
          "code": "EMAIL_DELIVERY_FAILED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "email",
              "redaction": "email",
              "rustName": "email",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Email delivery failed",
          "name": "EmailFailed"
        },
        {
          "code": "DEBUG_INFO",
          "fields": [
            {
              "isExtension": true,
              "outputName": "sensitiveButShown",
              "redaction": "skip",
              "rustName": "sensitive_but_shown",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Debug info",
          "name": "DebugInfo"
        },
        {
          "code": "PAYMENT_FAILED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "cardNumber",
              "redaction": "card",
              "rustName": "card_number",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Payment failed",
          "name": "PaymentFailed"
        },
        {
          "code": "API_INVALID_KEY",
          "fields": [
            {
              "isExtension": true,
              "outputName": "apiKey",
              "redaction": "first4",
              "rustName": "api_key",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Invalid API key",
          "name": "InvalidKey"
        },
        {
          "code": "AUTH_TOKEN_EXPIRED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "token",
              "redaction": "last4",
              "rustName": "token",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Token expired",
          "name": "TokenExpired"
        },
        {
          "code": "AUTH_SESSION_INVALID",
          "fields": [
            {
              "isExtension": true,
              "outputName": "sessionId",
              "redaction": {
                "fixed": 4
              },
              "rustName": "session_id",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Session invalid",
          "name": "SessionInvalid"
        },
        {
          "code": "DEBUG_REQUEST_LOGGED",
          "fields": [
            {
              "isExtension": true,
              "outputName": "requestId",
              "redaction": "none",
              "rustName": "request_id",
              "ty": "String"
            }
          ],
          "httpStatus": 500,
          "message": "Request logged",
          "name": "RequestLogged"
        }
      ]
    }
    "###);
}

#[test]
fn test_error_with_status_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let error_with_status = find_error_by_name(errors, "ErrorWithStatus").unwrap();

    assert_json_snapshot!(error_with_status, @r#"
    {
      "typeName": "ErrorWithStatus",
      "variants": [
        {
          "code": "RESOURCE_NOT_FOUND",
          "fields": [],
          "httpStatus": 404,
          "message": "Resource not found",
          "name": "NotFound"
        },
        {
          "code": "REQUEST_BAD",
          "fields": [],
          "httpStatus": 400,
          "message": "Bad request",
          "name": "BadRequest"
        },
        {
          "code": "SERVICE_UNAVAILABLE",
          "fields": [],
          "httpStatus": 503,
          "message": "Service unavailable",
          "name": "ServiceUnavailable"
        },
        {
          "code": "INTERNAL_ERROR",
          "fields": [],
          "httpStatus": 500,
          "message": "Internal error",
          "name": "InternalError"
        }
      ]
    }
    "#);
}

#[test]
fn test_error_with_help_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let error_with_help = find_error_by_name(errors, "ErrorWithHelp").unwrap();

    assert_json_snapshot!(error_with_help, @r#"
    {
      "typeName": "ErrorWithHelp",
      "variants": [
        {
          "code": "CONFIG_ERROR",
          "fields": [],
          "help": "Check your configuration file",
          "httpStatus": 500,
          "message": "Configuration error",
          "name": "ConfigError"
        }
      ]
    }
    "#);
}

#[test]
fn test_prefixed_error_catalog() {
    let entries = error_metadata();
    let metadata: Vec<_> = entries.iter().map(|e| e.metadata).collect();
    let catalog = serde_json::to_value(&metadata).unwrap();
    let errors = catalog.as_array().unwrap();
    let prefixed_error = find_error_by_name(errors, "PrefixedError").unwrap();

    assert_json_snapshot!(prefixed_error, @r#"
    {
      "codePrefix": "APOLLO",
      "typeName": "PrefixedError",
      "variants": [
        {
          "code": "APOLLO_GRAPH_VALIDATION_FAILED",
          "fields": [],
          "httpStatus": 500,
          "message": "Graph validation failed",
          "name": "ValidationFailed"
        },
        {
          "code": "APOLLO_SCHEMA_ERROR",
          "fields": [],
          "httpStatus": 500,
          "message": "Schema error",
          "name": "SchemaError"
        }
      ]
    }
    "#);
}

#[test]
fn test_transparent_wrapper_error_catalog() {
    // Use error_catalog() which expands transparent variants
    let catalog = error_catalog();
    let catalog_json = serde_json::to_value(&catalog).unwrap();
    let errors = catalog_json.as_array().unwrap();
    let transparent_wrapper = find_error_by_name(errors, "TransparentWrapperError").unwrap();

    // Transparent variants are expanded to show the inner type's variants
    assert_json_snapshot!(transparent_wrapper, @r#"
    {
      "typeName": "TransparentWrapperError",
      "variants": [
        {
          "code": "APP_ERROR",
          "fields": [],
          "httpStatus": 500,
          "message": "Application error",
          "name": "ApplicationError"
        },
        {
          "code": "DB_CONNECTION_FAILED",
          "fields": [],
          "help": "Check your database credentials",
          "httpStatus": 503,
          "message": "Database connection failed",
          "name": "DatabaseError"
        },
        {
          "code": "NETWORK_TIMEOUT",
          "fields": [
            {
              "isExtension": true,
              "outputName": "timeoutMs",
              "redaction": "none",
              "rustName": "timeout_ms",
              "ty": "u64"
            }
          ],
          "httpStatus": 504,
          "message": "Network timeout after {timeout_ms}ms",
          "name": "NetworkTimeout"
        }
      ]
    }
    "#);
}

#[test]
fn test_transparent_to_struct_error_catalog() {
    // Use error_catalog() which expands transparent variants pointing to structs
    let catalog = error_catalog();
    let catalog_json = serde_json::to_value(&catalog).unwrap();
    let errors = catalog_json.as_array().unwrap();
    let transparent_to_struct = find_error_by_name(errors, "TransparentToStructError").unwrap();

    // Transparent variants pointing to structs are expanded to show the struct's single variant
    assert_json_snapshot!(transparent_to_struct, @r#"
    {
      "typeName": "TransparentToStructError",
      "variants": [
        {
          "code": "WRAPPER_DIRECT",
          "fields": [],
          "httpStatus": 500,
          "message": "Direct enum error",
          "name": "Direct"
        },
        {
          "code": "STRUCT_TEST_CONFIG_ERROR",
          "fields": [
            {
              "isExtension": true,
              "outputName": "port",
              "redaction": "none",
              "rustName": "port",
              "ty": "u16"
            },
            {
              "isExtension": true,
              "outputName": "configPath",
              "redaction": "none",
              "rustName": "config_path",
              "ty": "String"
            }
          ],
          "help": "Check your configuration file",
          "httpStatus": 400,
          "message": "Configuration error: invalid port {port}",
          "name": "ConfigStructError"
        },
        {
          "code": "STRUCT_TEST_SIMPLE",
          "fields": [],
          "httpStatus": 500,
          "message": "Simple struct error occurred",
          "name": "SimpleStructError"
        }
      ]
    }
    "#);
}
