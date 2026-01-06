//! Support for regular expressions in configuration.
//!
//! Regular expressions are parsed from string patterns in YAML.
//!
//! The `#[configuration]` macro automatically injects `#[serde(with = "...")]`
//! for Regex fields.

use crate::Validate;

/// Re-export `regex::Regex` so users don't need to add the dependency.
pub use regex::Regex;

/// Serde helper for regular expressions.
///
/// Automatically applied by `#[configuration]` macro for `regex::Regex` fields.
pub mod serde {
    pub use serde_regex::*;
}

impl Validate for Regex {}
