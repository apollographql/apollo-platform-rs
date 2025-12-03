//! Field definitions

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
