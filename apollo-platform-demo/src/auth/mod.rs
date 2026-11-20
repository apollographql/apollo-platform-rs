//! JWT authentication and authorization.
//!
//! This module provides JWT validation and claims extraction for the MCP gateway.

mod layer;

pub(crate) use layer::AuthLayer;

use std::collections::HashSet;

use apollo_errors::Error;
use apollo_opentelemetry::{span_attr, traced};
use http::StatusCode;
use jsonwebtoken::{DecodingKey, TokenData, Validation, decode};
use miette::Diagnostic;
use serde::{Deserialize, Serialize};

/// JWT claims payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Claims {
    /// Subject (user identifier)
    #[serde(default)]
    pub sub: String,
    /// Expiration time (Unix timestamp)
    #[serde(default)]
    pub exp: Option<u64>,
    /// Issued at time (Unix timestamp)
    #[serde(default)]
    pub iat: Option<u64>,
    /// Authorization claims (e.g., "calc:use", "admin:read")
    #[serde(default)]
    pub claims: Vec<String>,
}

impl Claims {
    /// Creates empty claims for anonymous access.
    pub fn anonymous() -> Self {
        Self {
            sub: String::new(),
            exp: None,
            iat: None,
            claims: Vec::new(),
        }
    }

    /// Checks if these claims include all of the required claims.
    pub fn has_all_claims(&self, required: &[String]) -> bool {
        required.iter().all(|r| self.claims.contains(r))
    }
}

// @readme:derive-error:start
/// Errors that can occur during JWT validation.
#[derive(Debug, Error, Diagnostic)]
pub(crate) enum AuthError {
    #[error(
        "invalid Authorization header format, expected 'Bearer <token>' but got scheme '{auth_scheme}'"
    )]
    #[diagnostic(code(auth::invalid_header))]
    #[http_status(StatusCode::UNAUTHORIZED)]
    InvalidAuthHeader {
        /// The authentication scheme the client attempted (e.g. `"Basic"`), or empty if the
        /// header had no scheme token at all. Captured so clients can see in the response
        /// body which scheme was rejected.
        #[extension] // @readme:extension-field
        auth_scheme: String,
    },

    #[error("invalid JWT: {reason}")]
    #[diagnostic(code(auth::invalid_token))]
    #[http_status(StatusCode::UNAUTHORIZED)]
    InvalidToken {
        #[extension]
        reason: String,
    },

    #[error("JWT has expired")]
    #[diagnostic(code(auth::expired_token))]
    #[http_status(StatusCode::UNAUTHORIZED)]
    ExpiredToken,
}
// @readme:derive-error:end

/// Validates a JWT token and extracts claims.
#[traced("auth.validate_jwt")]
pub(crate) fn validate_jwt(token: &str, secret: &str) -> Result<Claims, AuthError> {
    // Tokens without `exp` are accepted; when present, it is still validated (the default).
    let validation = Validation {
        required_spec_claims: HashSet::new(),
        ..Validation::default()
    };

    let token_data: TokenData<Claims> = DecodingKey::from_secret(secret.as_bytes())
        .and_then(|key| decode(token, &key, &validation))
        .map_err(|e| match e.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::ExpiredToken,
            _ => AuthError::InvalidToken {
                reason: e.to_string(),
            },
        })?;

    span_attr!(
        "user.subject" = token_data.claims.sub.as_str(),
        "user.claims_count" = token_data.claims.claims.len() as i64
    );
    Ok(token_data.claims)
}

/// Extracts a bearer token from an Authorization header value.
pub(crate) fn extract_bearer_token(auth_header: &str) -> Result<&str, AuthError> {
    let parts: Vec<&str> = auth_header.splitn(2, ' ').collect();
    if parts.len() != 2 || !parts[0].eq_ignore_ascii_case("bearer") {
        return Err(AuthError::InvalidAuthHeader {
            auth_scheme: parts.first().copied().unwrap_or_default().to_string(),
        });
    }
    Ok(parts[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header, encode};

    fn create_test_token(claims: &Claims, secret: &str) -> String {
        encode(
            &Header::default(),
            claims,
            &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn validate_jwt_with_valid_token() {
        let secret = "test-secret";
        let claims = Claims {
            sub: "user123".to_string(),
            exp: Some(u64::MAX),
            iat: Some(0),
            claims: vec!["calc:use".to_string()],
        };
        let token = create_test_token(&claims, secret);

        let result = validate_jwt(&token, secret).unwrap();
        assert_eq!(result.sub, "user123");
        assert!(result.claims.contains(&"calc:use".to_string()));
    }

    #[test]
    fn validate_jwt_accepts_token_without_exp() {
        let secret = "test-secret";
        let token = encode(
            &Header::default(),
            &serde_json::json!({ "sub": "user123" }),
            &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
        )
        .unwrap();

        let result = validate_jwt(&token, secret).unwrap();
        assert_eq!(result.sub, "user123");
        assert_eq!(result.exp, None);
    }

    #[test]
    fn validate_jwt_with_invalid_secret() {
        let claims = Claims {
            sub: "user123".to_string(),
            exp: Some(u64::MAX),
            iat: Some(0),
            claims: vec![],
        };
        let token = create_test_token(&claims, "secret1");

        let result = validate_jwt(&token, "secret2");
        assert!(matches!(result, Err(AuthError::InvalidToken { .. })));
    }

    #[test]
    fn validate_jwt_with_expired_token() {
        let secret = "test-secret";
        let claims = Claims {
            sub: "user123".to_string(),
            exp: Some(0), // Expired
            iat: Some(0),
            claims: vec![],
        };
        let token = create_test_token(&claims, secret);

        let result = validate_jwt(&token, secret);
        assert!(matches!(result, Err(AuthError::ExpiredToken)));
    }

    #[test]
    fn extract_bearer_token_valid() {
        assert_eq!(extract_bearer_token("Bearer abc123").unwrap(), "abc123");
        assert_eq!(extract_bearer_token("bearer xyz789").unwrap(), "xyz789");
    }

    #[test]
    fn extract_bearer_token_invalid() {
        assert!(matches!(
            extract_bearer_token("Basic abc123"),
            Err(AuthError::InvalidAuthHeader { auth_scheme }) if auth_scheme == "Basic"
        ));
        // Header has no space: the whole value is treated as the scheme.
        assert!(matches!(
            extract_bearer_token("abc123"),
            Err(AuthError::InvalidAuthHeader { auth_scheme }) if auth_scheme == "abc123"
        ));
    }

    #[test]
    fn claims_has_all_claims() {
        let claims = Claims {
            sub: "user".to_string(),
            exp: None,
            iat: None,
            claims: vec!["calc:use".to_string(), "admin:read".to_string()],
        };

        assert!(claims.has_all_claims(&[]));
        assert!(claims.has_all_claims(&["calc:use".to_string()]));
        assert!(claims.has_all_claims(&["calc:use".to_string(), "admin:read".to_string()]));
        assert!(!claims.has_all_claims(&["missing:claim".to_string()]));
    }
}
