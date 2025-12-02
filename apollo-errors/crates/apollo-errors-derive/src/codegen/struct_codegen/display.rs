//! Display trait implementation generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::{parse_format_string, redaction_strategy_to_tokens};
use crate::ir::StructDefinition;

/// Generate the Display trait implementation
pub fn generate_display_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let message = &ir.error_message;

    let referenced_fields = parse_format_string(message);

    let body = if referenced_fields.is_empty() {
        quote! { write!(f, #message) }
    } else {
        let field_redactions: Vec<_> = referenced_fields
            .iter()
            .filter_map(|field_name| {
                let field = ir.fields.iter().find(|f| f.rust_name == field_name)?;
                let field_ident = &field.rust_name;
                let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
                let redacted_name =
                    syn::Ident::new(&format!("{field_name}_redacted"), field_ident.span());

                Some(quote! {
                    let #redacted_name = ::apollo_errors_core::private::redact_value(
                        &self.#field_ident.to_string(),
                        #strategy_tokens
                    );
                })
            })
            .collect();

        let mut display_message = message.clone();
        for field_name in &referenced_fields {
            if ir.fields.iter().any(|f| f.rust_name == field_name) {
                display_message = display_message.replace(
                    &format!("{{{field_name}}}"),
                    &format!("{{{field_name}_redacted}}"),
                );
            }
        }

        quote! {
            #(#field_redactions)*
            write!(f, #display_message)
        }
    };

    quote! {
        #[automatically_derived]
        impl #impl_generics ::std::fmt::Display for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                #body
            }
        }
    }
}
