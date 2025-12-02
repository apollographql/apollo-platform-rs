//! Enum-level attribute parsing

use syn::{Attribute, Result};

/// Parse enum-level `#[error_props(code_prefix = "...")]` attribute
pub(crate) fn parse_code_prefix(attrs: &[Attribute]) -> Result<Option<String>> {
    let mut code_prefix = None;

    for attr in attrs {
        if attr.path().is_ident("error_props") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("code_prefix") {
                    let value = meta.value()?;
                    let s: syn::LitStr = value.parse()?;
                    code_prefix = Some(s.value());
                    Ok(())
                } else {
                    Err(meta.error("unknown error_props attribute; expected: code_prefix"))
                }
            })?;
        }
    }

    Ok(code_prefix)
}
