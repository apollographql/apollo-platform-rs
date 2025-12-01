//! Struct error definition

use syn::{Generics, Ident};

use super::code::DiagnosticCode;
use super::field::FieldDefinition;

/// A validated struct error definition ready for code generation
///
/// Struct errors are single-variant errors that don't need enum wrapping.
/// They have the same attributes as enum variants but at the struct level.
#[derive(Debug, Clone)]
pub struct StructDefinition {
    /// The name of the struct
    pub name: Ident,

    /// Generic parameters of the struct
    pub generics: Generics,

    /// Optional code prefix for the error code (from `#[error_props(code_prefix = "...")]`)
    pub code_prefix: Option<String>,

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

    /// Fields of this struct
    pub fields: Vec<FieldDefinition>,
}

impl StructDefinition {
    /// Validate the struct definition
    pub fn validate(&self) -> syn::Result<()> {
        if self.error_message.is_empty() {
            return Err(syn::Error::new_spanned(
                &self.name,
                "struct must have #[error(\"message\")] attribute",
            ));
        }

        if self.diagnostic_code.path.is_empty() {
            return Err(syn::Error::new_spanned(
                &self.name,
                "struct must have #[diagnostic(code(path::to::code))] attribute",
            ));
        }

        Ok(())
    }
}
