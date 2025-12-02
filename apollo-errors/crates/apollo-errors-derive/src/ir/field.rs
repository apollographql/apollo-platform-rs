//! Field definitions and redaction strategies

use heck::ToLowerCamelCase;
use syn::{Ident, Type};

/// A field within an error variant
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct FieldDefinition {
    /// The Rust identifier for this field
    pub(crate) rust_name: Ident,

    /// The output name in camelCase (for GraphQL/JSON)
    pub(crate) output_name: String,

    /// The type of this field (used for metadata generation)
    pub(crate) ty: Type,

    /// Whether this field has `#[extension]`
    pub(crate) is_extension: bool,

    /// Redaction strategy for this field
    pub(crate) redaction: RedactionStrategy,

    /// Whether this field has `#[related]` (for miette related diagnostics)
    pub(crate) is_related: bool,

    /// Whether this field has `#[source]` (implements both std::error::Error::source() and miette::Diagnostic::diagnostic_source())
    pub(crate) is_source: bool,

    /// Whether this field has `#[from]` (generates From<T> impl, implies #[source])
    pub(crate) is_from: bool,

    /// Whether this field has `#[source_code]` (for miette source code)
    pub(crate) is_source_code: bool,

    /// Label text for `#[label]` attribute (for miette labeled spans)
    pub(crate) label: Option<String>,
}

/// Redaction strategy for a field
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RedactionStrategy {
    /// No redaction - show value as-is
    None,

    /// Skip redaction even if there's a default at the enum level
    Skip,

    /// Show first N characters, redact the rest with asterisks
    Fixed(usize),

    /// Fully redact (replace with asterisks)
    Full,

    /// Show last 4 characters (credit cards, tokens)
    Last4,

    /// Show first 4 characters (API keys)
    First4,

    /// Credit card redaction - shows last 4, fixed length output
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

impl FieldDefinition {
    /// Convert a Rust snake_case field name to camelCase
    pub(crate) fn to_camel_case(s: &str) -> String {
        s.to_lower_camel_case()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camel_case_conversion() {
        assert_eq!(FieldDefinition::to_camel_case("snake_case"), "snakeCase");
        assert_eq!(
            FieldDefinition::to_camel_case("one_two_three"),
            "oneTwoThree"
        );
        assert_eq!(FieldDefinition::to_camel_case("already"), "already");
        assert_eq!(FieldDefinition::to_camel_case("a_b_c"), "aBC");
    }
}
