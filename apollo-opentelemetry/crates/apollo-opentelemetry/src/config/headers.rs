//! HTTP header types for telemetry configuration.

use std::collections::BTreeMap;
use std::ops::Deref;

use apollo_configuration::{ErrorCollector, Validate};
use apollo_redaction::Redacted;
use schemars::JsonSchema;
use serde::Deserialize;

/// A redacted header value.
///
/// Header values are redacted as they may contain secrets (e.g., Authorization tokens).
pub type RedactedHeaderValue = Redacted<String>;

/// A map of HTTP headers.
///
/// Header names and values are validated to ensure they contain only valid ASCII characters.
/// Values are wrapped in [`Redacted`] to prevent accidental exposure of secrets.
/// Uses BTreeMap for deterministic iteration order.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct HeaderMap(BTreeMap<String, RedactedHeaderValue>);

impl HeaderMap {
    /// Creates a new empty header map.
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Returns true if the header map is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the number of headers.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Inserts a header into the map.
    pub fn insert(&mut self, key: String, value: String) {
        self.0.insert(key, Redacted::new(value));
    }

    /// Returns an iterator over the header key-value pairs.
    ///
    /// Values are returned as references to the unredacted strings.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter().map(|(k, v)| (k, v.unredact()))
    }
}

impl Deref for HeaderMap {
    type Target = BTreeMap<String, RedactedHeaderValue>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<BTreeMap<String, String>> for HeaderMap {
    fn from(map: BTreeMap<String, String>) -> Self {
        Self(
            map.into_iter()
                .map(|(k, v)| (k, Redacted::new(v)))
                .collect(),
        )
    }
}

impl Validate for HeaderMap {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (key, value) in &self.0 {
            // Validate header name is valid ASCII and follows HTTP header name rules
            if !is_valid_header_name(key) {
                errors.nest(key.as_str()).report_simple(format!(
                    "invalid header name '{key}': must contain only valid HTTP header name characters"
                ));
            }

            // Validate header value is valid ASCII
            if !value.unredact().is_ascii() {
                errors.nest(key.as_str()).report_simple(format!(
                    "invalid header value for '{key}': must contain only ASCII characters"
                ));
            }
        }
    }
}

/// Check if a string is a valid HTTP header name.
///
/// Header names must be valid tokens according to RFC 7230.
fn is_valid_header_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }

    // Valid token characters per RFC 7230
    name.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '!' | '#'
                    | '$'
                    | '%'
                    | '&'
                    | '\''
                    | '*'
                    | '+'
                    | '-'
                    | '.'
                    | '^'
                    | '_'
                    | '`'
                    | '|'
                    | '~'
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_header_name() {
        assert!(is_valid_header_name("Content-Type"));
        assert!(is_valid_header_name("X-Custom-Header"));
        assert!(is_valid_header_name("Authorization"));
        assert!(is_valid_header_name("x-api-key"));
    }

    #[test]
    fn test_invalid_header_name() {
        assert!(!is_valid_header_name(""));
        assert!(!is_valid_header_name("Header Name")); // space
        assert!(!is_valid_header_name("Header:Name")); // colon
        assert!(!is_valid_header_name("Header\tName")); // tab
    }
}
