//! Intermediate Representation (IR) - Validated error definition model
//!
//! This module defines the typed, validated representation of an error definition
//! after parsing from the AST. The IR is used by the code generator to produce
//! the final trait implementations.

mod code;
mod field;
mod variant;

pub use code::DiagnosticCode;
pub use field::{FieldDefinition, RedactionStrategy};
pub use variant::{RegularVariantDefinition, TransparentVariantDefinition, VariantDefinition};

use syn::{Generics, Ident};

/// A validated error enum definition ready for code generation
#[derive(Debug, Clone)]
pub struct ErrorDefinition {
    /// The name of the error enum
    pub name: Ident,

    /// Generic parameters of the enum
    pub generics: Generics,

    /// Optional code prefix for all error codes (from `#[error_props(code_prefix = "...")]`)
    pub code_prefix: Option<String>,

    /// The error variants
    pub variants: Vec<VariantDefinition>,
}

impl ErrorDefinition {
    /// Validate the error definition
    pub fn validate(&self) -> syn::Result<()> {
        if self.variants.is_empty() {
            return Err(syn::Error::new_spanned(
                &self.name,
                "error enum must have at least one variant",
            ));
        }

        for variant in &self.variants {
            variant.validate()?;
        }

        Ok(())
    }
}
