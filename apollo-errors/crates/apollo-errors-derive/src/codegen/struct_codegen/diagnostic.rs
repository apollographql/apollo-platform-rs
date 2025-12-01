//! miette::Diagnostic trait implementation generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::StructDefinition;

/// Generate the miette::Diagnostic trait implementation
pub fn generate_diagnostic_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let code = &ir.diagnostic_code.full_code;

    let help_body = if let Some(help) = &ir.help_text {
        quote! { ::std::option::Option::Some(Box::new(#help.to_string())) }
    } else {
        quote! { ::std::option::Option::None }
    };

    let url_body = if let Some(url) = &ir.url {
        quote! { ::std::option::Option::Some(Box::new(#url.to_string())) }
    } else {
        quote! { ::std::option::Option::None }
    };

    let severity_body = if let Some(severity) = &ir.severity {
        let severity_variant = match severity.as_str() {
            "Warning" => quote! { ::miette::Severity::Warning },
            "Advice" => quote! { ::miette::Severity::Advice },
            _ => quote! { ::miette::Severity::Error },
        };
        quote! { ::std::option::Option::Some(#severity_variant) }
    } else {
        quote! { ::std::option::Option::None }
    };

    // Handle #[related] field
    let related_field = ir.fields.iter().find(|f| f.is_related);
    let related_body = if let Some(field) = related_field {
        let field_name = &field.rust_name;
        quote! {
            ::std::option::Option::Some(Box::new(
                self.#field_name.iter().map(|e| e as &dyn ::miette::Diagnostic)
            ))
        }
    } else {
        quote! { ::std::option::Option::None }
    };

    // Handle #[source] for diagnostic_source
    let source_field = ir.fields.iter().find(|f| f.is_source);
    let diagnostic_source_body = if let Some(field) = source_field {
        let field_name = &field.rust_name;
        quote! {
            ::std::option::Option::Some(&self.#field_name as &dyn ::miette::Diagnostic)
        }
    } else {
        quote! { ::std::option::Option::None }
    };

    // Handle #[source_code] field
    let source_code_field = ir.fields.iter().find(|f| f.is_source_code);
    let source_code_body = if let Some(field) = source_code_field {
        let field_name = &field.rust_name;
        quote! {
            ::std::option::Option::Some(&self.#field_name as &dyn ::miette::SourceCode)
        }
    } else {
        quote! { ::std::option::Option::None }
    };

    // Handle #[label] fields
    let label_fields: Vec<_> = ir.fields.iter().filter(|f| f.label.is_some()).collect();
    let labels_body = if label_fields.is_empty() {
        quote! { ::std::option::Option::None }
    } else {
        let label_exprs: Vec<_> = label_fields
            .iter()
            .map(|field| {
                let field_name = &field.rust_name;
                let label_text = field.label.as_ref().unwrap();
                if label_text.is_empty() {
                    quote! {
                        ::miette::LabeledSpan::at(self.#field_name.clone(), stringify!(#field_name))
                    }
                } else {
                    quote! {
                        ::miette::LabeledSpan::at(self.#field_name.clone(), #label_text)
                    }
                }
            })
            .collect();

        quote! {
            ::std::option::Option::Some(Box::new(vec![#(#label_exprs),*].into_iter()))
        }
    };

    quote! {
        #[automatically_derived]
        impl #impl_generics ::miette::Diagnostic for #name #ty_generics #where_clause {
            fn code<'a>(&'a self) -> ::std::option::Option<Box<dyn ::std::fmt::Display + 'a>> {
                ::std::option::Option::Some(Box::new(#code))
            }

            fn help<'a>(&'a self) -> ::std::option::Option<Box<dyn ::std::fmt::Display + 'a>> {
                #help_body
            }

            fn url<'a>(&'a self) -> ::std::option::Option<Box<dyn ::std::fmt::Display + 'a>> {
                #url_body
            }

            fn severity(&self) -> ::std::option::Option<::miette::Severity> {
                #severity_body
            }

            fn related<'a>(&'a self) -> ::std::option::Option<Box<dyn ::std::iter::Iterator<Item = &'a dyn ::miette::Diagnostic> + 'a>> {
                #related_body
            }

            fn diagnostic_source(&self) -> ::std::option::Option<&dyn ::miette::Diagnostic> {
                #diagnostic_source_body
            }

            fn source_code(&self) -> ::std::option::Option<&dyn ::miette::SourceCode> {
                #source_code_body
            }

            fn labels(&self) -> ::std::option::Option<Box<dyn ::std::iter::Iterator<Item = ::miette::LabeledSpan> + '_>> {
                #labels_body
            }
        }
    }
}
