//! Variant definition

use syn::Ident;

use super::code::DiagnosticCode;
use super::field::FieldDefinition;

/// A single variant of an error enum
#[derive(Debug, Clone)]
pub struct VariantDefinition {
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

impl VariantDefinition {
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
