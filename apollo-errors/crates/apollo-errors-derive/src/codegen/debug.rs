//! Debug trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::ErrorDefinition;

use super::helpers::{generate_regular_match_arms, generate_transparent_match_arms};

/// Generate the Debug trait implementation
pub fn generate_debug_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let regular_arms = generate_regular_match_arms(&ir.variants, |variant, _pattern| {
        let variant_name = &variant.name;
        let variant_str = variant_name.to_string();

        if variant.fields.is_empty() {
            quote! {
                f.debug_tuple(#variant_str).finish()
            }
        } else {
            let field_names: Vec<_> = variant.fields.iter().map(|f| &f.rust_name).collect();
            let field_strs: Vec<_> = variant
                .fields
                .iter()
                .map(|f| f.rust_name.to_string())
                .collect();

            quote! {
                let mut debug_struct = f.debug_struct(#variant_str);
                #(debug_struct.field(#field_strs, #field_names);)*
                debug_struct.finish()
            }
        }
    });

    let transparent_arms = generate_transparent_match_arms(&ir.variants, |variant, _pattern| {
        let variant_str = variant.name.to_string();
        quote! {
            f.debug_tuple(#variant_str).field(inner).finish()
        }
    });

    let match_arms: Vec<_> = regular_arms.into_iter().chain(transparent_arms).collect();

    quote! {
        #[automatically_derived]
        impl #impl_generics ::std::fmt::Debug for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                match self {
                    #(#match_arms)*
                }
            }
        }
    }
}
