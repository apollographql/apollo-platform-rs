//! Variant parsing

use syn::{Fields, Lit, Result};

use crate::ir::{RegularVariantDefinition, TransparentVariantDefinition, VariantDefinition};

use super::diagnostic::{parse_diagnostic_attrs, DiagnosticAttrs};
use super::field::parse_field;
use super::http_status::parse_http_status;

/// Parse a single variant
pub(crate) fn parse_variant(variant: syn::Variant) -> Result<VariantDefinition> {
    // Parse diagnostic attrs first to check for transparent
    let diagnostic_attrs = parse_diagnostic_attrs(&variant.attrs)?;

    // Check for #[diagnostic(transparent)]
    if diagnostic_attrs.transparent {
        return parse_transparent_variant(variant);
    }

    parse_regular_variant(variant, diagnostic_attrs)
}

/// Parse a regular (non-transparent) variant
fn parse_regular_variant(
    variant: syn::Variant,
    diagnostic_attrs: DiagnosticAttrs,
) -> Result<VariantDefinition> {
    // Parse #[error("...")] attribute
    let error_message = parse_error_message(&variant.attrs)?.ok_or_else(|| {
        syn::Error::new_spanned(
            &variant,
            "variant must have #[error(\"message\")] attribute",
        )
    })?;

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

    // Validate at most one #[from] field
    let from_count = fields.iter().filter(|f| f.is_from).count();
    if from_count > 1 {
        return Err(syn::Error::new_spanned(
            &variant.ident,
            "variant can have at most one #[from] field",
        ));
    }

    Ok(VariantDefinition::Regular(RegularVariantDefinition {
        name: variant.ident,
        error_message,
        diagnostic_code,
        help_text,
        url,
        severity,
        http_status,
        fields,
    }))
}

/// Parse a transparent variant
fn parse_transparent_variant(variant: syn::Variant) -> Result<VariantDefinition> {
    // Transparent variants should not have #[error("...")] - it's redundant
    if parse_error_message(&variant.attrs)?.is_some() {
        return Err(syn::Error::new_spanned(
            &variant,
            "transparent variant should not have #[error(\"...\")] attribute; \
             the inner type's Display impl is used automatically",
        ));
    }

    // Transparent variants must have exactly one unnamed field
    let inner_type = match variant.fields {
        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
            fields.unnamed.into_iter().next().unwrap().ty
        }
        _ => {
            return Err(syn::Error::new_spanned(
                &variant,
                "transparent variant must have exactly one unnamed field, e.g., `Variant(InnerError)`",
            ))
        }
    };

    Ok(VariantDefinition::Transparent(
        TransparentVariantDefinition {
            name: variant.ident,
            inner_type,
        },
    ))
}

/// Parse #[error("message")] attribute
fn parse_error_message(attrs: &[syn::Attribute]) -> Result<Option<String>> {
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
