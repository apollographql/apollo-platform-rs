use quote::quote;

pub(crate) fn generate_configuration_enum(input: syn::ItemEnum) -> syn::Result<proc_macro2::TokenStream> {
    let token_stream = quote! {
        #[derive(
            ::std::fmt::Debug,
            ::std::clone::Clone,
            ::apollo_configuration::private::schemars::JsonSchema,
            ::apollo_configuration::private::serde::Deserialize,
        )]
        #[serde(crate = "::apollo_configuration::private::serde")]
        #[schemars(crate = "::apollo_configuration::private::schemars")]
        #[serde(rename_all = "snake_case", deny_unknown_fields)]
        #input
    };

    Ok(token_stream)
}
