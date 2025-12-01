//! Variant definition

use syn::{Ident, Type};

use super::code::DiagnosticCode;
use super::field::FieldDefinition;

/// A single variant of an error enum - either regular or transparent
#[derive(Debug, Clone)]
pub enum VariantDefinition {
    /// A regular error variant with message, code, and fields
    Regular(RegularVariantDefinition),

    /// A transparent variant that forwards to an inner error type
    Transparent(TransparentVariantDefinition),
}

impl VariantDefinition {
    /// Validate the variant definition
    pub fn validate(&self) -> syn::Result<()> {
        match self {
            Self::Regular(v) => v.validate(),
            Self::Transparent(v) => v.validate(),
        }
    }
}

/// A regular error variant with its own message, code, and status
#[derive(Debug, Clone)]
pub struct RegularVariantDefinition {
    /// The variant name
    pub name: Ident,

    /// Error message from `#[error("...")]`
    pub error_message: String,

    /// Diagnostic code from `#[diagnostic(code(...))]`
    pub diagnostic_code: DiagnosticCode,

    /// Optional help text from `#[diagnostic(help(...))]`
    pub help_text: Option<String>,

    /// Optional URL from `#[diagnostic(url(...))]`
    pub url: Option<String>,

    /// Optional severity from `#[diagnostic(severity(...))]`
    pub severity: Option<String>,

    /// Optional HTTP status code from `#[http_status(...)]`
    pub http_status: Option<u16>,

    /// Fields of this variant
    pub fields: Vec<FieldDefinition>,
}

impl RegularVariantDefinition {
    /// Validate the variant definition
    pub fn validate(&self) -> syn::Result<()> {
        if self.error_message.is_empty() {
            return Err(syn::Error::new_spanned(
                &self.name,
                "variant must have #[error(\"message\")] attribute",
            ));
        }

        if self.diagnostic_code.path.is_empty() {
            return Err(syn::Error::new_spanned(
                &self.name,
                "variant must have #[code(path::to::code)] attribute",
            ));
        }

        Ok(())
    }
}

/// A transparent variant that forwards to an inner error type
#[derive(Debug, Clone)]
pub struct TransparentVariantDefinition {
    /// The variant name
    pub name: Ident,

    /// The inner error type this variant forwards to
    pub inner_type: Type,
}

impl TransparentVariantDefinition {
    /// Validate the variant definition
    pub fn validate(&self) -> syn::Result<()> {
        // Transparent variants just need a valid inner type, which is ensured at parse time
        Ok(())
    }
}
