//! Support for redacted fields in configuration.
use crate::{ErrorCollector, Validate};

/// Re-export `regex::Regex` so users don't need to add the dependency.
pub use regex::Regex;
use apollo_redaction::Redacted;

impl<T, R> Validate for Redacted<T, R> where T: Validate {
    fn validate(&self, errors: ErrorCollector) {
        self.unredact().validate(errors);
    }
}
