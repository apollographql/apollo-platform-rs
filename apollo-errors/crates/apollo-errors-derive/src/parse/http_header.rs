//! HTTP header attribute parsing

use syn::{Attribute, Lit, Result};

/// Parse #[http_header("Header-Name")] attribute from a field
pub(crate) fn parse_http_header(attrs: &[Attribute]) -> Result<Option<String>> {
    for attr in attrs {
        if attr.path().is_ident("http_header") {
            let lit: Lit = attr.parse_args()?;
            if let Lit::Str(s) = lit {
                let header_name = s.value();

                if header_name.is_empty() {
                    return Err(syn::Error::new_spanned(
                        attr,
                        "HTTP header name cannot be empty",
                    ));
                }

                if !header_name.is_ascii() {
                    return Err(syn::Error::new_spanned(
                        attr,
                        "HTTP header name must be ASCII",
                    ));
                }

                return Ok(Some(header_name));
            }
            return Err(syn::Error::new_spanned(
                attr,
                "expected string literal for http_header name",
            ));
        }
    }
    Ok(None)
}
