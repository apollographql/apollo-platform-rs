//! Debug trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::ErrorDefinition;

use super::helpers::build_variant_pattern;

/// Generate the Debug trait implementation
pub fn generate_debug_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let match_arms: Vec<_> = ir
        .variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);
            let variant_str = variant_name.to_string();

            if variant.fields.is_empty() {
                quote! {
                    Self::#variant_name => f.debug_tuple(#variant_str).finish(),
                }
            } else {
                let field_names: Vec<_> = variant.fields.iter().map(|f| &f.rust_name).collect();
                let field_strs: Vec<_> = variant
                    .fields
                    .iter()
                    .map(|f| f.rust_name.to_string())
                    .collect();

                quote! {
                    Self::#variant_name #pattern => {
                        let mut debug_struct = f.debug_struct(#variant_str);
                        #(debug_struct.field(#field_strs, #field_names);)*
                        debug_struct.finish()
                    }
                }
            }
        })
        .collect();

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
