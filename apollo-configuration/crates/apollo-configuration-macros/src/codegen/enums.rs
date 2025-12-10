use quote::quote;

use crate::ir::ConfigEnumDefinition;
use crate::ir::VariantDefinition;

fn generate_variant(variant: VariantDefinition) -> syn::Variant {
    let VariantDefinition {
        name,
        attrs,
        fields,
    } = variant;

    syn::Variant {
        attrs,
        ident: name,
        fields,
        discriminant: None,
    }
}

pub(crate) fn generate_configuration_enum(
    ir: ConfigEnumDefinition,
) -> proc_macro2::TokenStream {
    let ConfigEnumDefinition {
        enum_token,
        name,
        vis,
        generics,
        attrs,
        derive_helper_attrs,
        variants,
    } = ir;

    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let output_variants: Vec<_> = variants.into_iter().map(generate_variant).collect();

    quote! {
        #(#attrs)*
        #[derive(
            ::std::fmt::Debug,
            ::std::clone::Clone,
            ::apollo_configuration::private::schemars::JsonSchema,
            ::apollo_configuration::private::serde::Deserialize,
        )]
        #[serde(crate = "::apollo_configuration::private::serde")]
        #[schemars(crate = "::apollo_configuration::private::schemars")]
        #[serde(rename_all = "snake_case", deny_unknown_fields)]
        #(#derive_helper_attrs)*
        #vis #enum_token #name #generics {
            #( #output_variants ),*
        }

        impl #impl_generics ::apollo_configuration::Configuration for #name #ty_generics #where_clause {}
    }
}
