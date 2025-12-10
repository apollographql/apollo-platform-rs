use quote::quote;

use crate::ir::ConfigEnumDefinition;
use crate::ir::VariantDefinition;

fn generate_variant(variant: &VariantDefinition) -> syn::Variant {
    syn::Variant {
        attrs: variant.attrs.clone(),
        ident: variant.name.clone(),
        fields: variant.fields.clone(),
        discriminant: None,
    }
}

fn generate_default_impl(
    name: &syn::Ident,
    generics: &syn::Generics,
    default_variant: &VariantDefinition,
) -> proc_macro2::TokenStream {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let variant_name = &default_variant.name;

    // Generate the default value based on the variant's fields
    let default_value = match &default_variant.fields {
        syn::Fields::Unit => quote! { Self::#variant_name },
        syn::Fields::Unnamed(_) => quote! { Self::#variant_name(Default::default()) },
        syn::Fields::Named(fields) => {
            let field_defaults = fields.named.iter().map(|f| {
                let field_name = f.ident.as_ref().unwrap();
                quote! { #field_name: Default::default() }
            });
            quote! { Self::#variant_name { #( #field_defaults ),* } }
        }
    };

    quote! {
        #[automatically_derived]
        impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
            fn default() -> Self {
                #default_value
            }
        }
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

    // Find the default variant, if any
    let default_variant = variants.iter().find(|v| v.is_default);
    let default_impl = default_variant
        .map(|v| generate_default_impl(&name, &generics, v))
        .unwrap_or_default();

    let output_variants: Vec<_> = variants.iter().map(generate_variant).collect();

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

        #default_impl

        impl #impl_generics ::apollo_configuration::Configuration for #name #ty_generics #where_clause {}
    }
}
