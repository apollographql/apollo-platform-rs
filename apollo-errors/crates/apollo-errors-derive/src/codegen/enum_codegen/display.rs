//! Display trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::{parse_format_string, redaction_strategy_to_tokens};
use crate::ir::{EnumDefinition, VariantDefinition};

use super::helpers::{build_transparent_pattern, build_variant_pattern};

/// Generate the Display trait implementation
pub fn generate_display_impl(ir: &EnumDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let match_arms: Vec<_> = ir
        .variants
        .iter()
        .flat_map(|variant| {
            match variant {
                VariantDefinition::Regular(regular) => {
                    let variant_name = &regular.name;
                    let message = &regular.error_message;
                    let pattern = build_variant_pattern(regular);

                    // Find which fields are referenced in the format string
                    let referenced_fields = parse_format_string(message);

                    let arm = if referenced_fields.is_empty() {
                        // Simple case: no field interpolation
                        quote! {
                            Self::#variant_name #pattern => write!(f, #message),
                        }
                    } else {
                        // Complex case: need to redact fields before formatting
                        let field_redactions: Vec<_> = referenced_fields
                            .iter()
                            .map(|field_name| {
                                // Find the field definition
                                let field =
                                    regular.fields.iter().find(|f| f.rust_name == field_name);

                                if let Some(field) = field {
                                    let field_ident = &field.rust_name;
                                    let strategy_tokens =
                                        redaction_strategy_to_tokens(&field.redaction);
                                    let redacted_name = syn::Ident::new(
                                        &format!("{field_name}_redacted"),
                                        field_ident.span(),
                                    );

                                    quote! {
                                        let #redacted_name = ::apollo_errors_core::private::redact_value(
                                            &#field_ident.to_string(),
                                            #strategy_tokens
                                        );
                                    }
                                } else {
                                    // Field not found in variant - will use as-is
                                    quote! {}
                                }
                            })
                            .collect();

                        // Build format string with _redacted suffix for redacted fields
                        let mut display_message = message.clone();
                        for field_name in &referenced_fields {
                            if regular.fields.iter().any(|f| f.rust_name == field_name) {
                                display_message = display_message.replace(
                                    &format!("{{{field_name}}}"),
                                    &format!("{{{field_name}_redacted}}"),
                                );
                            }
                        }

                        quote! {
                            Self::#variant_name #pattern => {
                                #(#field_redactions)*
                                write!(f, #display_message)
                            }
                        }
                    };
                    vec![arm]
                }
                VariantDefinition::Transparent(transparent) => {
                    let variant_name = &transparent.name;
                    let pattern = build_transparent_pattern(transparent);
                    vec![quote! {
                        Self::#variant_name #pattern => ::std::fmt::Display::fmt(inner, f),
                    }]
                }
            }
        })
        .collect();

    quote! {
        #[automatically_derived]
        impl #impl_generics ::std::fmt::Display for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                match self {
                    #(#match_arms)*
                }
            }
        }
    }
}
