//! Diagnostic attribute parsing

use syn::{Attribute, Result};

/// Holds all parsed diagnostic attributes for a variant
pub(crate) struct DiagnosticAttrs {
    pub(crate) code: Option<String>,
    pub(crate) help: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) severity: Option<String>,
}

/// Parse all #[diagnostic(...)] attributes in a single pass
pub(crate) fn parse_diagnostic_attrs(attrs: &[Attribute]) -> Result<DiagnosticAttrs> {
    let mut diagnostic_attrs = DiagnosticAttrs {
        code: None,
        help: None,
        url: None,
        severity: None,
    };

    for attr in attrs {
        if attr.path().is_ident("diagnostic") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("code") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let path: syn::Path = content.parse()?;

                    // Convert path segments to SCREAMING_SNAKE_CASE code
                    // e.g., auth::invalid_credentials -> AUTH_INVALID_CREDENTIALS
                    // or just MY_ERROR -> MY_ERROR
                    let code: String = path
                        .segments
                        .iter()
                        .map(|segment| segment.ident.to_string().to_uppercase())
                        .collect::<Vec<_>>()
                        .join("_");

                    diagnostic_attrs.code = Some(code);
                    Ok(())
                } else if meta.path.is_ident("help") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let lit: syn::LitStr = content.parse()?;
                    diagnostic_attrs.help = Some(lit.value());
                    Ok(())
                } else if meta.path.is_ident("url") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let lit: syn::LitStr = content.parse()?;
                    diagnostic_attrs.url = Some(lit.value());
                    Ok(())
                } else if meta.path.is_ident("severity") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let ident: syn::Ident = content.parse()?;
                    diagnostic_attrs.severity = Some(ident.to_string());
                    Ok(())
                } else {
                    Err(meta.error(
                        "unknown diagnostic attribute; expected one of: code, help, url, severity",
                    ))
                }
            })?;
        }
    }

    Ok(diagnostic_attrs)
}
