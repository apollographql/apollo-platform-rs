//! apollo_errors::Error trait implementation generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::redaction_strategy_to_tokens;
use crate::ir::{RedactionStrategy, StructDefinition};

use super::helpers::generate_field_value_with_redaction;

/// Generate the apollo_errors::Error trait implementation
pub fn generate_apollo_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let http_status = ir.http_status.unwrap_or(500);

    // Generate extension field values
    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value_with_redaction)
        .collect();

    let to_json_body = generate_to_json_body(&extension_fields);
    let to_graphql_body = generate_to_graphql_body(ir);
    let to_debug_body = generate_to_debug_body(ir);
    let to_text_body = generate_to_text_body();
    let to_html_body = generate_to_html_body(ir);

    quote! {
        #[automatically_derived]
        impl #impl_generics ::apollo_errors_core::Error for #name #ty_generics #where_clause {
            fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
                #to_json_body
            }

            fn to_debug(&self) -> ::std::string::String {
                #to_debug_body
            }

            fn to_html(&self) -> ::std::string::String {
                #to_html_body
            }

            fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
                #to_graphql_body
            }

            fn to_text(&self) -> ::std::string::String {
                #to_text_body
            }

            fn http_status(&self) -> u16 {
                #http_status
            }
        }
    }
}

fn generate_to_json_body(extension_fields: &[TokenStream]) -> TokenStream {
    if extension_fields.is_empty() {
        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                ::std::result::Result::Ok(serde_json::json!({
                    "error": __code,
                    "message": __message
                }))
            }
        }
    } else {
        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let mut __obj = serde_json::json!({
                    "error": __code,
                    "message": __message
                });
                if let serde_json::Value::Object(ref mut __map) = __obj {
                    #(
                        let (__key, __value) = #extension_fields;
                        __map.insert(__key.to_string(), __value);
                    )*
                }
                ::std::result::Result::Ok(__obj)
            }
        }
    }
}

fn generate_to_graphql_body(ir: &StructDefinition) -> TokenStream {
    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value_with_redaction)
        .collect();

    if extension_fields.is_empty() {
        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                ::std::result::Result::Ok(serde_json::json!({
                    "message": __message,
                    "extensions": {
                        "code": __code
                    }
                }))
            }
        }
    } else {
        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let mut __extensions = serde_json::json!({
                    "code": __code
                });
                if let serde_json::Value::Object(ref mut __map) = __extensions {
                    #(
                        let (__key, __value) = #extension_fields;
                        __map.insert(__key.to_string(), __value);
                    )*
                }
                ::std::result::Result::Ok(serde_json::json!({
                    "message": __message,
                    "extensions": __extensions
                }))
            }
        }
    }
}

fn generate_to_debug_body(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let name_str = name.to_string();

    let field_debug_items: Vec<_> = ir
        .fields
        .iter()
        .map(|field| {
            let rust_name = &field.rust_name;
            let field_name_str = rust_name.to_string();

            let value_expr = match field.redaction {
                RedactionStrategy::None | RedactionStrategy::Skip => {
                    quote! { format!("{:?}", self.#rust_name) }
                }
                _ => {
                    let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
                    quote! {
                        ::apollo_errors_core::private::redact_value(
                            &self.#rust_name.to_string(),
                            #strategy_tokens
                        )
                    }
                }
            };

            quote! { format!("{}: {}", #field_name_str, #value_expr) }
        })
        .collect();

    if field_debug_items.is_empty() {
        quote! { #name_str.to_string() }
    } else {
        quote! {
            format!("{} {{ {} }}", #name_str, [#(#field_debug_items),*].join(", "))
        }
    }
}

fn generate_to_text_body() -> TokenStream {
    quote! {
        {
            let __code = ::miette::Diagnostic::code(self)
                .map(|c| c.to_string())
                .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
            let __message = ::std::string::ToString::to_string(self);
            format!("[{}] {}", __code, __message)
        }
    }
}

fn generate_to_html_body(ir: &StructDefinition) -> TokenStream {
    let html_field_items: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(|field| {
            let rust_name = &field.rust_name;
            let output_name = &field.output_name;

            let value_expr = match field.redaction {
                RedactionStrategy::None | RedactionStrategy::Skip => {
                    quote! { format!("{}", self.#rust_name) }
                }
                _ => {
                    let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
                    quote! {
                        ::apollo_errors_core::private::redact_value(
                            &self.#rust_name.to_string(),
                            #strategy_tokens
                        )
                    }
                }
            };

            quote! {
                format!("<div class=\"error-field\"><span class=\"field-name\">{}:</span> <span class=\"field-value\">{}</span></div>",
                    #output_name,
                    #value_expr
                )
            }
        })
        .collect();

    let extensions_html = if html_field_items.is_empty() {
        quote! { ::std::string::String::new() }
    } else {
        quote! {
            {
                let mut __fields = Vec::new();
                #(__fields.push(#html_field_items);)*
                format!("\n<div class=\"error-extensions\">\n{}\n</div>", __fields.join("\n"))
            }
        }
    };

    quote! {
        {
            let __code = ::miette::Diagnostic::code(self)
                .map(|c| c.to_string())
                .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
            let __message = ::std::string::ToString::to_string(self);
            let __help_html = ::miette::Diagnostic::help(self)
                .map(|h| format!("<p class=\"error-help\">{}</p>", h))
                .unwrap_or_default();
            let __extensions_html = #extensions_html;
            format!(
                "<div class=\"error\">\n<h3 class=\"error-code\">{}</h3>\n<p class=\"error-message\">{}</p>\n{}{}\n</div>",
                __code,
                __message,
                __help_html,
                __extensions_html
            )
        }
    }
}
