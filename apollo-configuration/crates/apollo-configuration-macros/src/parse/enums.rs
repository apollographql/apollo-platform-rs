use syn::spanned::Spanned as _;

use crate::ir::VariantDefinition;

/// The arguments to a `#[config]` variant attribute.
#[derive(Default)]
struct VariantArgs {
    /// Whether this variant is marked as the default.
    is_default: bool,
}

/// Parse a `#[config]` variant attribute.
fn parse_config_attribute(attr: &syn::Attribute) -> syn::Result<VariantArgs> {
    let mut args = VariantArgs::default();

    // Support plain `#[config]` w/o arguments
    if let syn::Meta::Path(_) = &attr.meta {
        return Ok(args);
    }

    attr.parse_nested_meta(|meta| {
        let ident = meta.path.require_ident()?;
        match ident.to_string().as_str() {
            "default" => {
                args.is_default = true;
            }
            _ => return Err(meta.error("unrecognized config attribute for variant")),
        }
        Ok(())
    })?;

    Ok(args)
}

pub(crate) fn parse_variant(input: syn::Variant) -> syn::Result<VariantDefinition> {
    let syn::Variant {
        attrs,
        ident,
        fields,
        discriminant: _,
    } = input;

    let (config_attrs, attrs): (Vec<_>, Vec<_>) = attrs
        .into_iter()
        .partition(|attr| attr.path().is_ident("config"));

    let args = match config_attrs.as_slice() {
        [] => Default::default(),
        [attr] => parse_config_attribute(attr)?,
        [_attr, extra, ..] => {
            return Err(syn::Error::new(
                extra.span(),
                "only one #[config] attribute is allowed per variant",
            ));
        }
    };

    Ok(VariantDefinition {
        name: ident,
        attrs,
        fields,
        is_default: args.is_default,
    })
}
