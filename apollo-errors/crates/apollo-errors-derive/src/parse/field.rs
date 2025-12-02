//! Field parsing

use syn::{Attribute, Result};

use crate::ir::{FieldDefinition, RedactionStrategy};

/// Parse a field
pub fn parse_field(field: syn::Field) -> Result<FieldDefinition> {
    // Check if field has #[extension] attribute
    let is_extension = has_attribute(&field.attrs, "extension");

    // Check if field has #[related] attribute
    let is_related = has_attribute(&field.attrs, "related");

    // Check if field has #[from] attribute (implies #[source])
    let is_from = has_attribute(&field.attrs, "from");

    // Check if field has #[source] attribute (or #[from] which implies #[source])
    let is_source = has_attribute(&field.attrs, "source") || is_from;

    // Check if field has #[source_code] attribute
    let is_source_code = has_attribute(&field.attrs, "source_code");

    // Parse #[label] attribute
    let label = parse_label(&field.attrs)?;

    // Parse redaction strategy
    let redaction = parse_redaction(&field.attrs)?;

    let rust_name = field
        .ident
        .clone()
        .ok_or_else(|| syn::Error::new_spanned(&field, "fields must be named"))?;

    // Convert rust_name to camelCase for output
    let output_name = FieldDefinition::to_camel_case(&rust_name.to_string());

    Ok(FieldDefinition {
        rust_name,
        output_name,
        ty: field.ty,
        is_extension,
        redaction,
        is_related,
        is_source,
        is_from,
        is_source_code,
        label,
    })
}

/// Parse #[label(...)] attribute
pub fn parse_label(attrs: &[Attribute]) -> Result<Option<String>> {
    for attr in attrs {
        if attr.path().is_ident("label") {
            // Check if it has arguments
            if let syn::Meta::List(meta_list) = &attr.meta {
                let lit: syn::LitStr = syn::parse2(meta_list.tokens.clone())?;
                return Ok(Some(lit.value()));
            }
            // No arguments means use the field name as label
            return Ok(Some(String::new()));
        }
    }
    Ok(None)
}

/// Check if an attribute list contains a specific attribute
pub fn has_attribute(attrs: &[Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident(name))
}

/// Parse #[redact(...)] attribute
pub fn parse_redaction(attrs: &[Attribute]) -> Result<RedactionStrategy> {
    let mut redaction = RedactionStrategy::None;

    for attr in attrs {
        if attr.path().is_ident("redact") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("skip") {
                    redaction = RedactionStrategy::Skip;
                    Ok(())
                } else if meta.path.is_ident("all") {
                    redaction = RedactionStrategy::Full;
                    Ok(())
                } else if meta.path.is_ident("fixed") {
                    let value = meta.value()?;
                    let n: syn::LitInt = value.parse()?;
                    redaction = RedactionStrategy::Fixed(n.base10_parse()?);
                    Ok(())
                } else if meta.path.is_ident("last4") {
                    redaction = RedactionStrategy::Last4;
                    Ok(())
                } else if meta.path.is_ident("first4") {
                    redaction = RedactionStrategy::First4;
                    Ok(())
                } else if meta.path.is_ident("card") {
                    redaction = RedactionStrategy::Card;
                    Ok(())
                } else if meta.path.is_ident("password") {
                    redaction = RedactionStrategy::Password;
                    Ok(())
                } else if meta.path.is_ident("email") {
                    redaction = RedactionStrategy::Email;
                    Ok(())
                } else if meta.path.is_ident("ip") {
                    redaction = RedactionStrategy::Ip;
                    Ok(())
                } else if meta.path.is_ident("url") {
                    redaction = RedactionStrategy::Url;
                    Ok(())
                } else {
                    Err(meta.error("unknown redaction strategy; expected one of: skip, all, fixed, last4, first4, card, password, email, ip, url"))
                }
            })?;
        }
    }

    Ok(redaction)
}
