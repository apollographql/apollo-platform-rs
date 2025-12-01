//! Debug trait implementation generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::StructDefinition;

/// Generate the Debug trait implementation
pub fn generate_debug_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let name_str = name.to_string();

    if ir.fields.is_empty() {
        quote! {
            #[automatically_derived]
            impl #impl_generics ::std::fmt::Debug for #name #ty_generics #where_clause {
                fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    f.debug_struct(#name_str).finish()
                }
            }
        }
    } else {
        let field_names: Vec<_> = ir.fields.iter().map(|f| &f.rust_name).collect();
        let field_strs: Vec<_> = ir.fields.iter().map(|f| f.rust_name.to_string()).collect();

        quote! {
            #[automatically_derived]
            impl #impl_generics ::std::fmt::Debug for #name #ty_generics #where_clause {
                fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    let mut debug_struct = f.debug_struct(#name_str);
                    #(debug_struct.field(#field_strs, &self.#field_names);)*
                    debug_struct.finish()
                }
            }
        }
    }
}
