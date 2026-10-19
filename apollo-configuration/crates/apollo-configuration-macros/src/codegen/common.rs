use quote::ToTokens as _;
use syn::parse_quote;

use crate::ir::DefaultValue;
use crate::ir::FieldDefinition;

/// Generate a `#[serde(default)]` attribute for the given field.
///
/// Returns `None` if the field does not have a default value.
pub(super) fn generate_serde_default_attribute(
    field: &FieldDefinition,
    default_fn: Option<&syn::Path>,
) -> Option<syn::Attribute> {
    match field.default_value()? {
        DefaultValue::Default => Some(parse_quote! {
            #[serde(default)]
        }),
        DefaultValue::Value(_value) => {
            let default_fn = default_fn
                .expect("custom value means an auxiliary function was defined")
                .to_token_stream()
                .to_string();

            Some(parse_quote! { #[serde(default = #default_fn)] })
        }
    }
}

/// Returns the path to a field's custom default value function.
pub(super) fn default_fn_path(ident: &syn::Ident, generics: &syn::Generics) -> syn::Path {
    let (_, ty_generics, _) = generics.split_for_impl();
    let turbofish = ty_generics.as_turbofish();
    parse_quote!(#ident #turbofish)
}

fn attr_is_rename(attr: &syn::Attribute) -> bool {
    if !(attr.path().is_ident("serde") || attr.path().is_ident("schemars")) {
        return false;
    }

    attr.parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
        .is_ok_and(|args| args.iter().any(|arg| arg.path().is_ident("rename")))
}

/// Generates a `#[schemars(rename)]` attribute for a type if there are generic parameters,
/// and no explicit rename yet.
pub(super) fn generate_schemars_rename(
    name: &syn::Ident,
    attrs: &[syn::Attribute],
    generics: &syn::Generics,
) -> Option<syn::Attribute> {
    if generics.params.is_empty() || attrs.iter().any(attr_is_rename) {
        return None;
    }

    let name = std::iter::once(name.to_string())
        .chain(generics.params.iter().filter_map(|param| match param {
            syn::GenericParam::Lifetime(_) => None,
            syn::GenericParam::Type(param) => Some(format!("{{{}}}", param.ident)),
            syn::GenericParam::Const(param) => Some(format!("{{{}}}", param.ident)),
        }))
        .collect::<Vec<String>>()
        .join("_");
    Some(parse_quote!(#[schemars(rename = #name)]))
}

#[cfg(test)]
mod tests {
    use super::attr_is_rename;
    use super::generate_schemars_rename;
    use syn::parse_quote;

    #[test]
    fn test_attr_is_rename() {
        assert!(attr_is_rename(&parse_quote!(#[serde(rename = "value")])));
        assert!(attr_is_rename(&parse_quote!(#[schemars(rename = "x{T}y")])));
        assert!(!attr_is_rename(&parse_quote!(#[other = "x{T}y"])));
        assert!(!attr_is_rename(&parse_quote!(#[serde(garbo = "value")])));
        assert!(!attr_is_rename(&parse_quote!(#[schemars(garbo = "x{T}y")])));
    }

    #[test]
    fn no_rename_if_no_generics() {
        assert!(
            generate_schemars_rename(&parse_quote!(MyConfig), &[], &syn::Generics::default(),)
                .is_none()
        );
        assert!(
            generate_schemars_rename(
                &parse_quote!(MyConfig),
                &[parse_quote!(#[serde(rename = "YourConfig")])],
                &syn::Generics::default(),
            )
            .is_none()
        );
    }

    #[test]
    fn no_rename_if_explicit_name() {
        let generics: syn::Generics = parse_quote!(<const MIN: usize, T>);
        assert!(
            generate_schemars_rename(
                &parse_quote!(MyConfig),
                &[parse_quote!(#[schemars(rename = "YourConfig{T}")])],
                &generics,
            )
            .is_none()
        );
        assert!(
            generate_schemars_rename(
                &parse_quote!(MyConfig),
                &[parse_quote!(#[serde(rename = "YourConfig")])],
                &generics,
            )
            .is_none()
        );
    }

    #[test]
    fn rename_if_generics_and_no_explicit_name() {
        let const_generic: syn::Generics = parse_quote!(<const MIN: usize>);
        assert_eq!(
            generate_schemars_rename(&parse_quote!(MyConfig), &[], &const_generic,),
            Some(parse_quote!(#[schemars(rename = "MyConfig_{MIN}")])),
        );

        let type_generic: syn::Generics = parse_quote!(<Req, Res>);
        assert_eq!(
            generate_schemars_rename(&parse_quote!(MyConfig), &[], &type_generic,),
            Some(parse_quote!(#[schemars(rename = "MyConfig_{Req}_{Res}")])),
        );
    }
}
