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
