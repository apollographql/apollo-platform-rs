//! Redaction utilities for sensitive data in error messages
//!
//! This module provides field-level redaction strategies to protect sensitive information
//! when rendering errors to various output formats.
//!
//! # Redaction Strategies
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/redaction_strategies.mmd"))]
//!
//! # Usage
//!
//! Redaction strategies are typically applied via the `#[redact(...)]` attribute
//! on error fields:
//!
//! ```rust,ignore
//! #[derive(Debug, thiserror::Error, Diagnostic, Error)]
//! pub enum AuthError {
//!     #[error("Login failed")]
//!     #[diagnostic(code(auth::failed))]
//!     LoginFailed {
//!         #[extension]
//!         email: String,  // No redaction
//!
//!         #[extension]
//!         #[redact(password)]
//!         password: String,  // Always shows "********"
//!
//!         #[extension]
//!         #[redact(first4)]
//!         api_key: String,  // Shows "sk_l***" for "sk_live_123"
//!     },
//! }
//! ```
//!
//! The `redact_value` function is used internally by the derive macro and is not
//! part of the public API. Users should apply redaction via the `#[redact(...)]` attribute.

use serde::Serialize;
use std::fmt::Display;

/// Strategy for redacting sensitive data
///
/// This enum is used in [`FieldMetadata`](crate::metadata::FieldMetadata) to indicate
/// how a field's value should be redacted when rendered in error output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RedactionStrategy {
    /// No redaction
    None,
    /// Skip redaction (same as None, but explicit)
    Skip,
    /// Show first N characters, redact rest
    Fixed(usize),
    /// Full redaction
    Full,
    /// Show last 4 characters (credit cards, tokens)
    Last4,
    /// Show first 4 characters (API keys)
    First4,
    /// Credit card redaction - shows last 4, fixed length output to hide card length
    Card,
    /// Password redaction - fixed length output to hide password length
    Password,
    /// Email redaction - shows first/last char of local part, full domain
    Email,
    /// IP address redaction - shows first two octets for IPv4, first groups for IPv6
    Ip,
    /// URL redaction - shows path only, redacts scheme/auth/host
    Url,
}

/// Redact a value according to the given strategy
///
/// This is an internal helper function used by the derive macro. Users should use the
/// `#[redact(...)]` attribute on error fields instead of calling this directly.
#[doc(hidden)]
pub fn redact_value<T: Display>(value: &T, strategy: RedactionStrategy) -> String {
    match strategy {
        RedactionStrategy::None | RedactionStrategy::Skip => value.to_string(),

        RedactionStrategy::Fixed(n) => {
            let s = value.to_string();
            if s.len() <= n {
                s
            } else {
                let visible = &s[..n];
                let redacted_count = s.len() - n;
                format!("{}{}", visible, "*".repeat(redacted_count))
            }
        }

        RedactionStrategy::Email => {
            let s = value.to_string();
            redact_email(&s)
        }

        RedactionStrategy::Ip => {
            let s = value.to_string();
            redact_ip(&s)
        }

        RedactionStrategy::Url => {
            let s = value.to_string();
            redact_url(&s)
        }

        RedactionStrategy::Full => "*".repeat(value.to_string().len().max(6)),

        RedactionStrategy::Last4 => {
            let s = value.to_string();
            if s.len() <= 4 {
                "*".repeat(s.len().max(4))
            } else {
                let redacted_count = s.len() - 4;
                format!("{}{}", "*".repeat(redacted_count), &s[redacted_count..])
            }
        }

        RedactionStrategy::First4 => {
            let s = value.to_string();
            if s.len() <= 4 {
                "*".repeat(s.len().max(4))
            } else {
                format!("{}***", &s[..4])
            }
        }

        RedactionStrategy::Card => {
            // Credit card redaction: preserves format but redacts all but last 4 digits
            // Examples:
            //   "4242424242424242" -> "************4242"
            //   "4242-4242-4242-4242" -> "****-****-****-4242"
            //   " 4242 4242 4242 4242 " -> " **** **** **** 4242 "
            let s = value.to_string();

            // Find positions of all digits
            let digit_positions: Vec<_> = s
                .char_indices()
                .filter(|(_, c)| c.is_ascii_digit())
                .collect();

            if digit_positions.is_empty() {
                return s;
            }

            // Determine how many digits to redact (all but last 4)
            let total_digits = digit_positions.len();
            let redact_count = total_digits.saturating_sub(4);

            // Build result by replacing first N digits with asterisks
            let mut result = s.chars().collect::<Vec<_>>();
            for (idx, (pos, _)) in digit_positions.iter().enumerate() {
                if idx < redact_count {
                    result[*pos] = '*';
                }
            }

            result.into_iter().collect()
        }

        RedactionStrategy::Password => {
            // Password redaction: always shows fixed length "********"
            // This hides the actual password length
            "********".to_string()
        }
    }
}

fn redact_url(url: &str) -> String {
    // For URLs/connection strings, redact everything before the path, show path
    // postgres://user:pass@host/db -> ****/db
    // https://api.example.com/v1/users -> ****/v1/users
    if let Some(pos) = url.find("://") {
        if let Some(slash_pos) = url[pos + 3..].find('/') {
            let path_start = pos + 3 + slash_pos;
            format!("****{}", &url[path_start..])
        } else {
            "****".to_string() // Just domain, no path
        }
    } else {
        url.to_string()
    }
}

fn redact_email(email: &str) -> String {
    // For emails: show first/last char of local part, full domain
    if let Some(at_pos) = email.find('@') {
        let local = &email[..at_pos];
        let domain = &email[at_pos..];

        if local.len() <= 2 {
            format!("*{domain}")
        } else {
            let first = &local[..1];
            let last = &local[local.len() - 1..];
            format!("{first}***{last}{domain}")
        }
    } else {
        email.to_string()
    }
}

fn redact_ip(ip: &str) -> String {
    // For IPs: show first two octets/groups, redact the rest
    // Handle both IPv4 (dot-separated) and IPv6 (colon-separated)
    if ip.contains(':') {
        // IPv6 or SocketAddrV6 - show first 4 groups
        let parts: Vec<&str> = ip.split(':').collect();
        if parts.len() >= 4 {
            format!(
                "{}:{}:{}:{}:****:****:****:****",
                parts[0], parts[1], parts[2], parts[3]
            )
        } else {
            "****:****:****:****:****:****:****:****".to_string()
        }
    } else {
        // IPv4 or SocketAddrV4 - show first two octets
        let parts: Vec<&str> = ip.split('.').collect();
        if parts.len() == 4 {
            format!("{}.{}.*.*", parts[0], parts[1])
        } else {
            // Fallback for malformed input
            ip.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_none() {
        assert_eq!(
            redact_value(&"password", RedactionStrategy::None),
            "password"
        );
        assert_eq!(redact_value(&123, RedactionStrategy::None), "123");
    }

    #[test]
    fn test_redact_skip() {
        assert_eq!(redact_value(&"visible", RedactionStrategy::Skip), "visible");
    }

    #[test]
    fn test_redact_fixed() {
        assert_eq!(
            redact_value(&"password123", RedactionStrategy::Fixed(4)),
            "pass*******"
        );
        assert_eq!(redact_value(&"abc", RedactionStrategy::Fixed(4)), "abc");
        assert_eq!(redact_value(&"test", RedactionStrategy::Fixed(2)), "te**");
    }

    #[test]
    fn test_redact_full() {
        let redacted = redact_value(&"secret", RedactionStrategy::Full);
        assert_eq!(redacted, "******");

        let redacted_long = redact_value(&"verylongsecret", RedactionStrategy::Full);
        assert_eq!(redacted_long.len(), 14);
        assert!(redacted_long.chars().all(|c| c == '*'));
    }

    #[test]
    fn test_redact_url() {
        assert_eq!(
            redact_value(&"https://example.com/api/secret", RedactionStrategy::Url),
            "****/api/secret"
        );
        assert_eq!(
            redact_value(&"https://example.com", RedactionStrategy::Url),
            "****"
        );
        assert_eq!(
            redact_value(&"postgres://user:pass@host/db", RedactionStrategy::Url),
            "****/db"
        );
    }

    #[test]
    fn test_redact_last4() {
        assert_eq!(
            redact_value(&"1234567890", RedactionStrategy::Last4),
            "******7890"
        );
        assert_eq!(redact_value(&"abc", RedactionStrategy::Last4), "****");
        assert_eq!(
            redact_value(&"4242424242424242", RedactionStrategy::Last4),
            "************4242"
        );
    }

    #[test]
    fn test_redact_first4() {
        assert_eq!(
            redact_value(&"sk_live_abc123", RedactionStrategy::First4),
            "sk_l***"
        );
        assert_eq!(redact_value(&"abc", RedactionStrategy::First4), "****");
        assert_eq!(
            redact_value(&"api_key_secret", RedactionStrategy::First4),
            "api_***"
        );
    }

    #[test]
    fn test_redact_email() {
        assert_eq!(
            redact_value(&"user@example.com", RedactionStrategy::Email),
            "u***r@example.com"
        );
        assert_eq!(
            redact_value(&"ab@example.com", RedactionStrategy::Email),
            "*@example.com"
        );
    }

    #[test]
    fn test_redact_ip() {
        assert_eq!(
            redact_value(&"192.168.1.100", RedactionStrategy::Ip),
            "192.168.*.*"
        );
    }

    #[test]
    fn test_redact_card() {
        // Plain card - all digits redacted except last 4
        assert_eq!(
            redact_value(&"4242424242424242", RedactionStrategy::Card),
            "************4242"
        );
        // 15-digit Amex
        assert_eq!(
            redact_value(&"378282246310005", RedactionStrategy::Card),
            "***********0005"
        );
        // 19-digit card
        assert_eq!(
            redact_value(&"6011000000000000000", RedactionStrategy::Card),
            "***************0000"
        );
        // Short input - no redaction if <= 4 digits
        assert_eq!(redact_value(&"123", RedactionStrategy::Card), "123");
        // Card with dashes - format preserved
        assert_eq!(
            redact_value(&"4242-4242-4242-4242", RedactionStrategy::Card),
            "****-****-****-4242"
        );
        // Card with spaces - format preserved
        assert_eq!(
            redact_value(&"4242 4242 4242 4242", RedactionStrategy::Card),
            "**** **** **** 4242"
        );
        // Card with leading/trailing spaces - format preserved
        assert_eq!(
            redact_value(&"  4242424242424242  ", RedactionStrategy::Card),
            "  ************4242  "
        );
        // Card with mixed formatting - format preserved
        assert_eq!(
            redact_value(&" 4242-4242 4242-4242 ", RedactionStrategy::Card),
            " ****-**** ****-4242 "
        );
    }

    #[test]
    fn test_redact_password() {
        // All passwords show same fixed length regardless of actual length
        assert_eq!(
            redact_value(&"short", RedactionStrategy::Password),
            "********"
        );
        assert_eq!(
            redact_value(&"a_very_long_password_123!", RedactionStrategy::Password),
            "********"
        );
        assert_eq!(redact_value(&"x", RedactionStrategy::Password), "********");
    }
}
