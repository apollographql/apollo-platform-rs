//! HTTP status code attribute parsing

use syn::{Attribute, Result};

/// Parse #[http_status(code)] attribute
pub(crate) fn parse_http_status(attrs: &[Attribute]) -> Result<Option<u16>> {
    for attr in attrs {
        if attr.path().is_ident("http_status") {
            let lit: syn::LitInt = attr.parse_args()?;
            let status: u16 = lit.base10_parse()?;

            // Validate that it's a valid HTTP status code (100-599)
            if !(100..=599).contains(&status) {
                return Err(syn::Error::new_spanned(
                    lit,
                    "HTTP status code must be between 100 and 599",
                ));
            }

            return Ok(Some(status));
        }
    }
    Ok(None)
}
