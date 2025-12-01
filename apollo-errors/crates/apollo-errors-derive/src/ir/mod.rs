//! Intermediate Representation (IR) - Validated error definition model
//!
//! This module defines the typed, validated representation of an error definition
//! after parsing from the AST. The IR is used by the code generator to produce
//! the final trait implementations.

mod code;
mod field;
mod struct_def;
mod variant;

pub use code::DiagnosticCode;
pub use field::{FieldDefinition, RedactionStrategy};
pub use struct_def::StructDefinition;
pub use variant::{RegularVariantDefinition, TransparentVariantDefinition, VariantDefinition};

use syn::{Generics, Ident};

/// Top-level error definition - either an enum or a struct
#[derive(Debug, Clone)]
pub enum Definition {
    /// An enum error with multiple variants
    Enum(EnumDefinition),

    /// A struct error (single-variant)
    Struct(StructDefinition),
}

impl Definition {
    /// Get the name of the error type
    pub fn name(&self) -> &Ident {
        match self {
            Self::Enum(e) => &e.name,
            Self::Struct(s) => &s.name,
        }
    }

    /// Get the generics of the error type
    pub fn generics(&self) -> &Generics {
        match self {
            Self::Enum(e) => &e.generics,
            Self::Struct(s) => &s.generics,
        }
    }

    /// Get the code prefix if any
    pub fn code_prefix(&self) -> Option<&str> {
        match self {
            Self::Enum(e) => e.code_prefix.as_deref(),
            Self::Struct(s) => s.code_prefix.as_deref(),
        }
    }

    /// Validate the definition
    pub fn validate(&self) -> syn::Result<()> {
        match self {
            Self::Enum(e) => e.validate(),
            Self::Struct(s) => s.validate(),
        }
    }
}

/// A validated error enum definition ready for code generation
#[derive(Debug, Clone)]
pub struct EnumDefinition {
    /// The name of the error enum
    pub name: Ident,

    /// Generic parameters of the enum
    pub generics: Generics,

    /// Optional code prefix for all error codes (from `#[error_props(code_prefix = "...")]`)
    pub code_prefix: Option<String>,

    /// The error variants
    pub variants: Vec<VariantDefinition>,
}

impl EnumDefinition {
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

/// Type alias for backwards compatibility
pub type ErrorDefinition = EnumDefinition;
