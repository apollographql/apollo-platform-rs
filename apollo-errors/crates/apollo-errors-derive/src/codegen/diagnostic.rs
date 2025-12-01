//! miette::Diagnostic trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{ErrorDefinition, VariantDefinition};

use super::helpers::{
    build_transparent_pattern, build_variant_pattern, generate_regular_match_arms,
    generate_transparent_match_arms,
};

/// Generate the miette::Diagnostic trait implementation
pub fn generate_diagnostic_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    // Generate code() method for regular variants
    let code_regular_arms = generate_regular_match_arms(&ir.variants, |variant, _pattern| {
        let code = &variant.diagnostic_code.full_code;
        quote! {
            ::std::option::Option::Some(::std::boxed::Box::new(#code))
        }
    });

    // Generate code() method for transparent variants (delegate to inner)
    let code_transparent_arms =
        generate_transparent_match_arms(&ir.variants, |_variant, _pattern| {
            quote! { ::miette::Diagnostic::code(inner) }
        });

    let code_arms: Vec<_> = code_regular_arms
        .into_iter()
        .chain(code_transparent_arms)
        .collect();

    // Generate help() method for regular variants
    let help_regular_arms = generate_regular_match_arms(&ir.variants, |variant, _pattern| {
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

    // Generate help() method for transparent variants (delegate to inner)
    let help_transparent_arms =
        generate_transparent_match_arms(&ir.variants, |_variant, _pattern| {
            quote! { ::miette::Diagnostic::help(inner) }
        });

    let help_arms: Vec<_> = help_regular_arms
        .into_iter()
        .chain(help_transparent_arms)
        .collect();

    // Generate url() method for regular variants
    let url_regular_arms = generate_regular_match_arms(&ir.variants, |variant, _pattern| {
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

    // Generate url() method for transparent variants (delegate to inner)
    let url_transparent_arms =
        generate_transparent_match_arms(&ir.variants, |_variant, _pattern| {
            quote! { ::miette::Diagnostic::url(inner) }
        });

    let url_arms: Vec<_> = url_regular_arms
        .into_iter()
        .chain(url_transparent_arms)
        .collect();

    // Generate severity() method for regular variants
    let severity_regular_arms = generate_regular_match_arms(&ir.variants, |variant, _pattern| {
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

    // Generate severity() method for transparent variants (delegate to inner)
    let severity_transparent_arms =
        generate_transparent_match_arms(&ir.variants, |_variant, _pattern| {
            quote! { ::miette::Diagnostic::severity(inner) }
        });

    let severity_arms: Vec<_> = severity_regular_arms
        .into_iter()
        .chain(severity_transparent_arms)
        .collect();

    // Generate related() method
    let related_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .flat_map(|variant| {
            match variant {
                VariantDefinition::Regular(regular) => {
                    let variant_name = &regular.name;
                    let pattern = build_variant_pattern(regular);

                    // Find fields marked with #[related]
                    let related_fields: Vec<_> =
                        regular.fields.iter().filter(|f| f.is_related).collect();

                    let arm = if related_fields.is_empty() {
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
                    };
                    vec![arm]
                }
                VariantDefinition::Transparent(transparent) => {
                    let variant_name = &transparent.name;
                    let pattern = build_transparent_pattern(transparent);
                    vec![quote! {
                        Self::#variant_name #pattern => {
                            ::miette::Diagnostic::related(inner)
                        }
                    }]
                }
            }
        })
        .collect();

    // Generate diagnostic_source() method
    let diagnostic_source_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .flat_map(|variant| {
            match variant {
                VariantDefinition::Regular(regular) => {
                    let variant_name = &regular.name;
                    let pattern = build_variant_pattern(regular);

                    // Find field marked with #[source]
                    let source_field = regular.fields.iter().find(|f| f.is_source);

                    let arm = if let Some(field) = source_field {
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
                    };
                    vec![arm]
                }
                VariantDefinition::Transparent(transparent) => {
                    let variant_name = &transparent.name;
                    let pattern = build_transparent_pattern(transparent);
                    vec![quote! {
                        Self::#variant_name #pattern => {
                            ::miette::Diagnostic::diagnostic_source(inner)
                        }
                    }]
                }
            }
        })
        .collect();

    // Generate source_code() method
    let source_code_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .flat_map(|variant| {
            match variant {
                VariantDefinition::Regular(regular) => {
                    let variant_name = &regular.name;
                    let pattern = build_variant_pattern(regular);

                    // Find field marked with #[source_code]
                    let source_field = regular.fields.iter().find(|f| f.is_source_code);

                    let arm = if let Some(field) = source_field {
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
                    };
                    vec![arm]
                }
                VariantDefinition::Transparent(transparent) => {
                    let variant_name = &transparent.name;
                    let pattern = build_transparent_pattern(transparent);
                    vec![quote! {
                        Self::#variant_name #pattern => {
                            ::miette::Diagnostic::source_code(inner)
                        }
                    }]
                }
            }
        })
        .collect();

    // Generate labels() method
    let labels_arms: Vec<TokenStream> = ir
        .variants
        .iter()
        .flat_map(|variant| {
            match variant {
                VariantDefinition::Regular(regular) => {
                    let variant_name = &regular.name;
                    let pattern = build_variant_pattern(regular);

                    // Find fields marked with #[label]
                    let label_fields: Vec<_> = regular
                        .fields
                        .iter()
                        .filter(|f| f.label.is_some())
                        .collect();

                    let arm = if label_fields.is_empty() {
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
                    };
                    vec![arm]
                }
                VariantDefinition::Transparent(transparent) => {
                    let variant_name = &transparent.name;
                    let pattern = build_transparent_pattern(transparent);
                    vec![quote! {
                        Self::#variant_name #pattern => {
                            ::miette::Diagnostic::labels(inner)
                        }
                    }]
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
