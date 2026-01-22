//! HTTP header attribute parsing

use syn::{Attribute, Lit, Result};

/// Parse #[http_header("Header-Name")] attribute from a field
pub(crate) fn parse_http_header(attrs: &[Attribute]) -> Result<Option<String>> {
    for attr in attrs {
        if attr.path().is_ident("http_header") {
            let lit: Lit = attr.parse_args()?;
            if let Lit::Str(s) = lit {
                let header_name = s.value();

                if let Err(e) = http::HeaderName::from_bytes(header_name.as_bytes()) {
                    return Err(syn::Error::new_spanned(
                        attr,
                        format!("invalid HTTP header name: {e}"),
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
