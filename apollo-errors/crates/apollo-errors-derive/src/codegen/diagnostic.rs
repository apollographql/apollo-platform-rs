//! miette::Diagnostic trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::ErrorDefinition;

use super::helpers::{build_variant_pattern, generate_match_arms};

/// Generate the miette::Diagnostic trait implementation
pub fn generate_diagnostic_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    // Generate code() method
    let code_arms = generate_match_arms(&ir.variants, |variant, _pattern| {
        let code = &variant.diagnostic_code.full_code;
        quote! {
            ::std::option::Option::Some(::std::boxed::Box::new(#code))
        }
    });

    // Generate help() method
    let help_arms = generate_match_arms(&ir.variants, |variant, _pattern| {
        if let Some(help) = &variant.help_text {
            quote! {
                ::std::option::Option::Some(::std::boxed::Box::new(#help))
            }
        } else {
            quote! {
                ::std::option::Option::None
            }
        }
    });

    // Generate url() method
    let url_arms = generate_match_arms(&ir.variants, |variant, _pattern| {
        if let Some(url) = &variant.url {
            quote! {
                ::std::option::Option::Some(::std::boxed::Box::new(#url))
            }
        } else {
            quote! {
                ::std::option::Option::None
            }
        }
    });

    // Generate severity() method
    let severity_arms = generate_match_arms(&ir.variants, |variant, _pattern| {
        if let Some(severity) = &variant.severity {
            // Parse severity as an ident/path for the miette::Severity enum
            let severity_ident = syn::Ident::new(severity, proc_macro2::Span::call_site());
            quote! {
                ::std::option::Option::Some(::miette::Severity::#severity_ident)
            }
        } else {
            quote! {
                ::std::option::Option::None
            }
        }
    });

    // Generate related() method
    let related_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);

            // Find fields marked with #[related]
            let related_fields: Vec<_> = variant.fields.iter().filter(|f| f.is_related).collect();

            if related_fields.is_empty() {
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::None
                    }
                }
            } else {
                // Build iterator over all related fields
                let field_iters: Vec<_> = related_fields
                    .iter()
                    .map(|f| {
                        let field_name = &f.rust_name;
                        quote! {
                            #field_name.iter().map(|e| e as &dyn ::miette::Diagnostic)
                        }
                    })
                    .collect();

                // Chain all iterators together
                if field_iters.len() == 1 {
                    let iter = &field_iters[0];
                    quote! {
                        Self::#variant_name #pattern => {
                            ::std::option::Option::Some(::std::boxed::Box::new(#iter))
                        }
                    }
                } else {
                    // Chain multiple iterators
                    let first = &field_iters[0];
                    let rest = &field_iters[1..];
                    quote! {
                        Self::#variant_name #pattern => {
                            ::std::option::Option::Some(::std::boxed::Box::new(
                                #first #(.chain(#rest))*
                            ))
                        }
                    }
                }
            }
        })
        .collect();

    // Generate diagnostic_source() method
    let diagnostic_source_arms: Vec<TokenStream> = ir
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
                        ::std::option::Option::Some(#field_name as &dyn ::miette::Diagnostic)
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

    // Generate source_code() method
    let source_code_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);

            // Find field marked with #[source_code]
            let source_field = variant.fields.iter().find(|f| f.is_source_code);

            if let Some(field) = source_field {
                let field_name = &field.rust_name;
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::Some(#field_name as &dyn ::miette::SourceCode)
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

    // Generate labels() method
    let labels_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);

            // Find fields marked with #[label]
            let label_fields: Vec<_> = variant
                .fields
                .iter()
                .filter(|f| f.label.is_some())
                .collect();

            if label_fields.is_empty() {
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::None
                    }
                }
            } else {
                // Build labeled spans from fields
                let labels: Vec<_> = label_fields
                    .iter()
                    .filter_map(|f| {
                        let field_name = &f.rust_name;
                        // Use if let to safely access the label
                        let label_text = f.label.as_ref()?;

                        Some(if label_text.is_empty() {
                            // Use field name as label if no text provided
                            let field_name_str = field_name.to_string();
                            quote! {
                                ::miette::LabeledSpan::at(#field_name.clone(), #field_name_str)
                            }
                        } else {
                            quote! {
                                ::miette::LabeledSpan::at(#field_name.clone(), #label_text)
                            }
                        })
                    })
                    .collect();

                quote! {
                    Self::#variant_name #pattern => {
                        ::std::option::Option::Some(::std::boxed::Box::new(
                            vec![#(#labels),*].into_iter()
                        ))
                    }
                }
            }
        })
        .collect();

    quote! {
        #[automatically_derived]
        impl #impl_generics ::miette::Diagnostic for #name #ty_generics #where_clause {
            fn code<'a>(&'a self) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
                match self {
                    #(#code_arms)*
                }
            }

            fn help<'a>(&'a self) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
                match self {
                    #(#help_arms)*
                }
            }

            fn url<'a>(&'a self) -> ::std::option::Option<::std::boxed::Box<dyn ::std::fmt::Display + 'a>> {
                match self {
                    #(#url_arms)*
                }
            }

            fn severity(&self) -> ::std::option::Option<::miette::Severity> {
                match self {
                    #(#severity_arms)*
                }
            }

            fn related<'a>(&'a self) -> ::std::option::Option<::std::boxed::Box<dyn ::std::iter::Iterator<Item = &'a dyn ::miette::Diagnostic> + 'a>> {
                match self {
                    #(#related_arms)*
                }
            }

            fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
                match self {
                    #(#diagnostic_source_arms)*
                }
            }

            fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
                match self {
                    #(#source_code_arms)*
                }
            }

            fn labels(&self) -> ::std::option::Option<::std::boxed::Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>> {
                match self {
                    #(#labels_arms)*
                }
            }
        }
    }
}
