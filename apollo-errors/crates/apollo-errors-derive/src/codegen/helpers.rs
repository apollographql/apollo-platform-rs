//! Shared helper functions for code generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{FieldDefinition, RedactionStrategy};

/// Convert RedactionStrategy to tokens for code generation
pub(crate) fn redaction_strategy_to_tokens(strategy: &RedactionStrategy) -> TokenStream {
    match strategy {
        RedactionStrategy::None => quote! { ::apollo_errors_core::RedactionStrategy::None },
        RedactionStrategy::Skip => quote! { ::apollo_errors_core::RedactionStrategy::Skip },
        RedactionStrategy::Fixed(n) => {
            quote! { ::apollo_errors_core::RedactionStrategy::Fixed(#n) }
        }
        RedactionStrategy::Full => quote! { ::apollo_errors_core::RedactionStrategy::Full },
        RedactionStrategy::Last4 => quote! { ::apollo_errors_core::RedactionStrategy::Last4 },
        RedactionStrategy::First4 => quote! { ::apollo_errors_core::RedactionStrategy::First4 },
        RedactionStrategy::Card => quote! { ::apollo_errors_core::RedactionStrategy::Card },
        RedactionStrategy::Password => {
            quote! { ::apollo_errors_core::RedactionStrategy::Password }
        }
        RedactionStrategy::Email => quote! { ::apollo_errors_core::RedactionStrategy::Email },
        RedactionStrategy::Ip => quote! { ::apollo_errors_core::RedactionStrategy::Ip },
        RedactionStrategy::Url => quote! { ::apollo_errors_core::RedactionStrategy::Url },
    }
}

/// Parse a format string to find {field_name} placeholders
pub(crate) fn parse_format_string(format_str: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut chars = format_str.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                // Escaped brace {{
                chars.next();
                continue;
            }

            // Collect field name
            let mut field_name = String::new();
            while let Some(&ch) = chars.peek() {
                if ch == '}' {
                    chars.next();
                    break;
                } else if ch == ':' {
                    // Skip format specifiers like {field:?}
                    while let Some(&ch2) = chars.peek() {
                        chars.next();
                        if ch2 == '}' {
                            break;
                        }
                    }
                    break;
                }
                field_name.push(ch);
                chars.next();
            }

            if !field_name.is_empty() {
                fields.push(field_name);
            }
        }
    }

    fields
}

/// Generate downcast attempts for registry render functions
///
/// This generates the downcast chain that tries to match the error type
/// in various wrapper forms (direct, Box, Arc, Box<Arc>).
pub(crate) fn generate_downcast_attempts(name: &syn::Ident, method_name: &str) -> TokenStream {
    let method_ident = syn::Ident::new(method_name, name.span());
    quote! {
        if let Some(concrete) = error.downcast_ref::<#name>() {
            return Some(::apollo_errors_core::Error::#method_ident(concrete));
        }
        if let Some(boxed) = error.downcast_ref::<Box<#name>>() {
            return Some(::apollo_errors_core::Error::#method_ident(boxed.as_ref()));
        }
        if let Some(arc) = error.downcast_ref::<std::sync::Arc<#name>>() {
            return Some(::apollo_errors_core::Error::#method_ident(arc.as_ref()));
        }
        if let Some(box_arc) = error.downcast_ref::<Box<std::sync::Arc<#name>>>() {
            return Some(::apollo_errors_core::Error::#method_ident(box_arc.as_ref().as_ref()));
        }
        None
    }
}

/// Generate field metadata tokens for a single field
pub(crate) fn generate_field_metadata(field: &FieldDefinition) -> TokenStream {
    let rust_name = field.rust_name.to_string();
    let output_name = &field.output_name;
    let ty = &field.ty;
    let ty_str = quote!(#ty).to_string();
    let is_extension = field.is_extension;
    let redaction = redaction_strategy_to_tokens(&field.redaction);

    quote! {
        ::apollo_errors_core::FieldMetadata {
            rust_name: #rust_name,
            output_name: #output_name,
            ty: #ty_str,
            is_extension: #is_extension,
            redaction: #redaction,
        }
    }
}
