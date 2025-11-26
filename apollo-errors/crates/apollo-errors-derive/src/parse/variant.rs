//! Variant parsing

use syn::{Attribute, Fields, Lit, Result};

use crate::ir::VariantDefinition;

use super::diagnostic::parse_diagnostic_attrs;
use super::field::parse_field;
use super::http_status::parse_http_status;

/// Parse a single variant
pub fn parse_variant(
    variant: syn::Variant,
    code_prefix: Option<&str>,
) -> Result<VariantDefinition> {
    // Parse #[error("...")] attribute
    let error_message = parse_error_message(&variant.attrs)?.ok_or_else(|| {
        syn::Error::new_spanned(
            &variant,
            "variant must have #[error(\"message\")] attribute",
        )
    })?;

    // Parse #[diagnostic(...)] attributes
    let diagnostic_attrs = parse_diagnostic_attrs(&variant.attrs, code_prefix)?;

    let diagnostic_code = diagnostic_attrs.code.ok_or_else(|| {
        syn::Error::new_spanned(
            &variant,
            "variant must have #[diagnostic(code(...))] attribute",
        )
    })?;

    let help_text = diagnostic_attrs.help;
    let url = diagnostic_attrs.url;
    let severity = diagnostic_attrs.severity;

    // Parse #[http_status(...)] attribute
    let http_status = parse_http_status(&variant.attrs)?;

    // Parse fields
    let fields = match variant.fields {
        Fields::Named(fields) => fields
            .named
            .into_iter()
            .map(parse_field)
            .collect::<Result<Vec<_>>>()?,
        Fields::Unnamed(_) => {
            return Err(syn::Error::new_spanned(
                variant,
                "tuple variants are not supported, use named fields instead",
            ))
        }
        Fields::Unit => Vec::new(),
    };

    Ok(VariantDefinition {
        name: variant.ident,
        error_message,
        diagnostic_code,
        help_text,
        url,
        severity,
        http_status,
        fields,
    })
}

/// Parse #[error("message")] attribute
fn parse_error_message(attrs: &[Attribute]) -> Result<Option<String>> {
    for attr in attrs {
        if attr.path().is_ident("error") {
            // Parse the string literal directly from the attribute
            let lit: Lit = attr.parse_args()?;
            if let Lit::Str(s) = lit {
                return Ok(Some(s.value()));
            }
        }
    }
    Ok(None)
}
