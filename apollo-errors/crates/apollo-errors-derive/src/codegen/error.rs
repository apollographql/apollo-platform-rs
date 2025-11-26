//! std::error::Error trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::build_variant_pattern;
use crate::ir::ErrorDefinition;

/// Generate the std::error::Error trait implementation
pub fn generate_error_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    // Generate match arms for source() method
    let source_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);

            // Find field marked with #[source]
            let source_field = variant.fields.iter().find(|f| f.is_source);

            if let Some(field) = source_field {
                let field_name = &field.rust_name;
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::Some(#field_name as &(dyn ::std::error::Error + 'static))
                    }
                }
            } else {
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::None
                    }
                }
            }
        })
        .collect();

    quote! {
        #[automatically_derived]
        impl #impl_generics ::std::error::Error for #name #ty_generics #where_clause {
            fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
                match self {
                    #(#source_arms)*
                }
            }
        }
    }
}
