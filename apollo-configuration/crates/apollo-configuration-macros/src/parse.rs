use quote::quote;
use syn::Attribute;
use syn::Token;
use syn::parenthesized;
use syn::parse::Parser;
use syn::spanned::Spanned as _;

use crate::ir::DefaultValue;
use crate::ir::FieldDefinition;

/// The arguments to a `#[configuration]` struct/enum attribute.
#[derive(Default)]
pub(crate) struct ItemArgs {
    pub(crate) crate_: Option<syn::Path>,
}

/// The arguments to a `#[config]` field attribute.
#[derive(Default)]
struct FieldArgs {
    /// `Some` if the field is marked as required.
    required: Option<syn::Ident>,
    default_value: Option<DefaultValue>,
    with: Option<syn::Path>,
    /// Raw attributes for schemars.
    schemars_attrs: Vec<proc_macro2::TokenStream>,
}

pub(crate) fn parse_configuration_attribute(
    attr: proc_macro2::TokenStream,
) -> syn::Result<ItemArgs> {
    let mut args = ItemArgs::default();

    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("crate") {
            args.crate_ = Some(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error("unsupported `#[configuration]` property"))
        }
    });

    parser.parse2(attr)?;

    Ok(args)
}

/// Parse a `#[config]` field attribute.
///
/// Many `#[config]` options are passed through to eg. serde or schemars. In that case we don't
/// parse them fully, but write them back out as attributes so the underlying crates can handle
/// parsing.
fn parse_config_attribute(attr: &Attribute) -> syn::Result<FieldArgs> {
    let mut args = FieldArgs::default();

    // Support plain `#[config]` w/o arguments
    if let syn::Meta::Path(_) = &attr.meta {
        return Ok(args);
    }

    attr.parse_nested_meta(|meta| {
        let ident = meta.path.require_ident()?;
        match ident.to_string().as_str() {
            "required" if args.required.is_some() => {
                return Err(meta.error("duplicate #[config] attribute `required`"));
            }
            "required" if args.default_value.is_some() => {
                return Err(
                    meta.error("cannot combine #[config] attribute `required` and `default`")
                );
            }
            "required" => {
                args.required = Some(ident.clone());
            }
            "default" if args.default_value.is_some() => {
                return Err(meta.error("duplicate #[config] attribute `default`"));
            }
            "default" if args.required.is_some() => {
                return Err(
                    meta.error("cannot combine #[config] attribute `required` and `default`")
                );
            }
            "default" => {
                args.default_value = if meta.input.parse::<Token![=]>().is_ok() {
                    Some(DefaultValue::Value(meta.input.parse()?))
                } else {
                    Some(DefaultValue::Default)
                };
            }
            // validation attributes
            "range" | "length" | "pattern" => {
                let content;
                parenthesized!(content in meta.input);
                let attr: proc_macro2::TokenStream = content.parse()?;
                args.schemars_attrs.push(quote! { #ident ( #attr ) });
            }
            "with" if args.with.is_some() => {
                return Err(meta.error("duplicate #[config] attribute `with`"));
            }
            "with" => {
                meta.input.parse::<Token![=]>()?;
                args.with = Some(meta.input.parse::<syn::Path>()?);
            }
            _ => return Err(meta.error("unrecognized #[config] attribute")),
        }
        Ok(())
    })?;

    Ok(args)
}

pub(crate) fn parse_named_field(input: syn::Field) -> syn::Result<FieldDefinition> {
    let syn::Field {
        attrs,
        colon_token: _,
        ident,
        mutability: _,
        ty,
        vis,
    } = input;

    let ident = ident.expect("must be a named field");
    let (config_attrs, attrs): (Vec<_>, Vec<_>) = attrs
        .into_iter()
        .partition(|attr| attr.path().is_ident("config"));

    let args = match config_attrs.as_slice() {
        [] => Default::default(),
        [attr] => parse_config_attribute(attr)?,
        [_attr, extra, ..] => {
            return Err(syn::Error::new(
                extra.span(),
                "only one #[config] attribute is allowed per field",
            ));
        }
    };

    let FieldArgs {
        required,
        default_value,
        with,
        schemars_attrs,
    } = args;

    Ok(FieldDefinition {
        name: ident,
        ty,
        vis,
        attrs,
        required,
        default_value,
        with,
        schemars_attrs,
    })
}

#[cfg(test)]
mod tests {
    use quote::ToTokens;
    use syn::parse_quote;

    use super::*;

    #[test]
    fn required_attribute() {
        let args = parse_config_attribute(&parse_quote!(#[config])).unwrap();
        assert!(args.required.is_none());

        let args = parse_config_attribute(&parse_quote!(#[config(required)])).unwrap();
        assert!(args.required.is_some());

        let Err(err) = parse_config_attribute(&parse_quote!(#[config(required, required)])) else {
            panic!("should error on duplicate required");
        };
        assert_eq!(err.to_string(), "duplicate #[config] attribute `required`");
    }

    #[test]
    fn parse_custom_crate() {
        let result = parse_configuration_attribute(quote! {}).expect("should succeed");
        assert!(result.crate_.is_none(), "no crate specified");

        let result = parse_configuration_attribute(quote! { crate = apollo_configuration })
            .expect("should succeed");
        assert!(
            result
                .crate_
                .expect("must have a crate")
                .is_ident("apollo_configuration"),
            "single-ident path"
        );
        let result = parse_configuration_attribute(
            quote! { crate = wrapper_crate::reexports::configuration },
        )
        .expect("should succeed");
        assert_eq!(
            result
                .crate_
                .expect("must have a crate")
                .into_token_stream()
                .to_string(),
            "wrapper_crate :: reexports :: configuration",
            "colon-separated path",
        );
    }
}
