//! apollo_errors::Error trait implementation generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::StructDefinition;

use super::helpers::generate_field_value;
use crate::codegen::helpers::DEFAULT_JSONRPC_CODE;

/// Generate the apollo_errors::Error trait implementation
pub fn generate_apollo_impl(ir: &StructDefinition) -> TokenStream {
    let private = quote!(::apollo_errors::private);
    let serde_json_crate = quote!(#private::serde_json);

    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let message = &ir.error_message;
    let http_status = ir.http_status.unwrap_or(500);

    // Generate extension field values
    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value)
        .collect();

    let to_json_body = generate_to_json_body(message, &extension_fields);
    let to_graphql_body = generate_to_graphql_body(ir, message);
    let to_debug_body = generate_to_debug_body(ir);
    let to_text_body = generate_to_text_body(message);
    let to_html_body = generate_to_html_body(ir, message);
    let to_jsonrpc_body = generate_to_jsonrpc_body(ir);

    quote! {
        #[automatically_derived]
        impl #impl_generics ::apollo_errors::Error for #name #ty_generics #where_clause {
            fn to_json(&self) -> ::std::result::Result<#serde_json_crate::Value, #serde_json_crate::Error> {
                #to_json_body
            }

            fn to_debug(&self) -> ::std::string::String {
                #to_debug_body
            }

            fn to_html(&self) -> ::std::string::String {
                #to_html_body
            }

            fn to_graphql(&self) -> ::std::result::Result<#serde_json_crate::Value, #serde_json_crate::Error> {
                #to_graphql_body
            }

            fn to_text(&self) -> ::std::string::String {
                #to_text_body
            }

            fn http_status(&self) -> u16 {
                #http_status
            }

            fn to_jsonrpc(&self) -> ::std::result::Result<#serde_json_crate::Value, #serde_json_crate::Error> {
                #to_jsonrpc_body
            }
        }
    }
}

fn generate_to_json_body(message: &str, extension_fields: &[TokenStream]) -> TokenStream {
    let private = quote!(::apollo_errors::private);
    let serde_json_crate = quote!(#private::serde_json);

    if extension_fields.is_empty() {
        quote! {
            let code = ::apollo_errors::private::diagnostic_code(self);
            ::std::result::Result::Ok(#serde_json_crate::json!({
                "error": code,
                "message": #message
            }))
        }
    } else {
        quote! {
            let code = ::apollo_errors::private::diagnostic_code(self);
            let mut obj = #serde_json_crate::json!({
                "error": code,
                "message": #message
            });
            if let #serde_json_crate::Value::Object(ref mut map) = obj {
                #(
                    let (key, value) = #extension_fields;
                    map.insert(key.to_string(), value);
                )*
            }
            ::std::result::Result::Ok(obj)
        }
    }
}

fn generate_to_graphql_body(ir: &StructDefinition, message: &str) -> TokenStream {
    let private = quote!(::apollo_errors::private);
    let serde_json_crate = quote!(#private::serde_json);

    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value)
        .collect();

    if extension_fields.is_empty() {
        quote! {
            let code = ::apollo_errors::private::diagnostic_code(self);
            ::std::result::Result::Ok(#serde_json_crate::json!({
                "message": #message,
                "extensions": {
                    "code": code
                }
            }))
        }
    } else {
        quote! {
            let code = ::apollo_errors::private::diagnostic_code(self);
            let mut extensions = #serde_json_crate::json!({
                "code": code
            });
            if let #serde_json_crate::Value::Object(ref mut map) = extensions {
                #(
                    let (key, value) = #extension_fields;
                    map.insert(key.to_string(), value);
                )*
            }
            ::std::result::Result::Ok(#serde_json_crate::json!({
                "message": #message,
                "extensions": extensions
            }))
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

            quote! { format!("{}: {:?}", #field_name_str, self.#rust_name) }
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

fn generate_to_text_body(message: &str) -> TokenStream {
    quote! {
        let code = ::apollo_errors::private::diagnostic_code(self);
        format!("[{}] {}", code, #message)
    }
}

fn generate_to_html_body(ir: &StructDefinition, message: &str) -> TokenStream {
    let html_field_items: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(|field| {
            let rust_name = &field.rust_name;
            let output_name = &field.output_name;

            quote! {
                format!("<div class=\"error-field\"><span class=\"field-name\">{}:</span> <span class=\"field-value\">{}</span></div>",
                    #output_name,
                    ::apollo_errors::private::HtmlEscaped(&self.#rust_name)
                )
            }
        })
        .collect();

    let extensions_html = if html_field_items.is_empty() {
        quote! { ::std::string::String::new() }
    } else {
        quote! {
            {
                let mut fields = Vec::new();
                #(fields.push(#html_field_items);)*
                format!("\n<div class=\"error-extensions\">\n{}\n</div>", fields.join("\n"))
            }
        }
    };

    quote! {
        let code = ::apollo_errors::private::diagnostic_code(self);
        let help_html = ::apollo_errors::private::diagnostic_help(self)
            .map(|h| format!("<p class=\"error-help\">{}</p>", ::apollo_errors::private::HtmlEscaped(h)))
            .unwrap_or_default();
        let extensions_html = #extensions_html;
        format!(
            "<div class=\"error\">\n<h3 class=\"error-code\">{}</h3>\n<p class=\"error-message\">{}</p>\n{}{}\n</div>",
            ::apollo_errors::private::HtmlEscaped(code),
            ::apollo_errors::private::HtmlEscaped(#message),
            help_html,
            extensions_html
        )
    }
}

fn generate_to_jsonrpc_body(ir: &StructDefinition) -> TokenStream {
    let private = quote!(::apollo_errors::private);
    let serde_json_crate = quote!(#private::serde_json);

    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value)
        .collect();

    let jsonrpc_code = ir.jsonrpc_code.unwrap_or(DEFAULT_JSONRPC_CODE);

    // Use Display (self.to_string()) to get the interpolated message
    if extension_fields.is_empty() {
        quote! {
            let diagnostic_code = ::apollo_errors::private::diagnostic_code(self);
            let message = ::std::string::ToString::to_string(self);
            ::std::result::Result::Ok(#serde_json_crate::json!({
                "code": #jsonrpc_code,
                "message": message,
                "data": {
                    "diagnostic_code": diagnostic_code
                }
            }))
        }
    } else {
        quote! {
            let diagnostic_code = ::apollo_errors::private::diagnostic_code(self);
            let message = ::std::string::ToString::to_string(self);
            let mut data = #serde_json_crate::json!({
                "diagnostic_code": diagnostic_code
            });
            if let #serde_json_crate::Value::Object(ref mut map) = data {
                #(
                    let (key, value) = #extension_fields;
                    map.insert(key.to_string(), value);
                )*
            }
            ::std::result::Result::Ok(#serde_json_crate::json!({
                "code": #jsonrpc_code,
                "message": message,
                "data": data
            }))
        }
    }
}
