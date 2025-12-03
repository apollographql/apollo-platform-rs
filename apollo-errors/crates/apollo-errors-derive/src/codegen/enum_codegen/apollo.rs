//! apollo_errors::Error trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::redaction_strategy_to_tokens;
use crate::ir::{
    EnumDefinition, FieldDefinition, RedactionStrategy, RegularVariantDefinition, VariantDefinition,
};

use super::helpers::{generate_regular_match_arms, generate_transparent_match_arms};

/// Generate code to serialize a field value with redaction applied
fn generate_field_value_with_redaction(field: &FieldDefinition) -> TokenStream {
    let rust_name = &field.rust_name;
    let output_name = &field.output_name;

    match field.redaction {
        RedactionStrategy::None | RedactionStrategy::Skip => {
            quote! { (#output_name, serde_json::to_value(#rust_name).unwrap_or(serde_json::Value::Null)) }
        }
        _ => {
            let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
            quote! {
                (#output_name, serde_json::Value::String(
                    ::apollo_errors_core::private::redact_value(
                        &#rust_name.to_string(),
                        #strategy_tokens
                    )
                ))
            }
        }
    }
}

/// Generate redacted field values for extension fields in a variant
fn generate_extension_field_values(variant: &RegularVariantDefinition) -> Vec<TokenStream> {
    variant
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value_with_redaction)
        .collect()
}

/// Generate the apollo_errors::Error trait implementation
pub fn generate_apollo_error_impl(ir: &EnumDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let to_json_arms = generate_to_json_arms(&ir.variants);
    let to_debug_arms = generate_to_debug_arms(&ir.variants);
    let to_html_arms = generate_to_html_arms(&ir.variants);
    let to_graphql_arms = generate_to_graphql_arms(&ir.variants);
    let to_text_arms = generate_to_text_arms(&ir.variants);

    // Generate http_status() method for regular variants
    let http_status_regular_arms =
        generate_regular_match_arms(&ir.variants, |variant, _pattern| {
            // Default to 500 if not specified
            let status = variant.http_status.unwrap_or(500);
            quote! { #status }
        });

    // Generate http_status() method for transparent variants (delegates to inner)
    let http_status_transparent_arms =
        generate_transparent_match_arms(&ir.variants, |_variant, _pattern| {
            quote! { ::apollo_errors_core::Error::http_status(inner) }
        });

    quote! {
        #[automatically_derived]
        impl #impl_generics ::apollo_errors_core::Error for #name #ty_generics #where_clause {
            fn to_json(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
                match self {
                    #(#to_json_arms)*
                }
            }

            fn to_debug(&self) -> ::std::string::String {
                match self {
                    #(#to_debug_arms)*
                }
            }

            fn to_html(&self) -> ::std::string::String {
                match self {
                    #(#to_html_arms)*
                }
            }

            fn to_graphql(&self) -> ::std::result::Result<serde_json::Value, serde_json::Error> {
                match self {
                    #(#to_graphql_arms)*
                }
            }

            fn to_text(&self) -> ::std::string::String {
                match self {
                    #(#to_text_arms)*
                }
            }

            fn http_status(&self) -> u16 {
                match self {
                    #(#http_status_regular_arms)*
                    #(#http_status_transparent_arms)*
                }
            }
        }
    }
}

/// Generate match arms for to_json method (returns serde_json::Value)
/// Uses unique variable names (__code, __message) to avoid shadowing field bindings.
fn generate_to_json_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    let regular_arms = generate_regular_match_arms(variants, |variant, _pattern| {
        let field_values = generate_extension_field_values(variant);

        if field_values.is_empty() {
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
                            let (__key, __value) = #field_values;
                            __map.insert(__key.to_string(), __value);
                        )*
                    }
                    ::std::result::Result::Ok(__obj)
                }
            }
        }
    });

    let transparent_arms = generate_transparent_match_arms(variants, |_variant, _pattern| {
        quote! { ::apollo_errors_core::Error::to_json(inner) }
    });

    regular_arms.into_iter().chain(transparent_arms).collect()
}

/// Generate match arms for to_debug method
fn generate_to_debug_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    let regular_arms = generate_regular_match_arms(variants, |variant, _pattern| {
        // Generate field debug strings with redaction
        let field_debug_items: Vec<_> = variant
            .fields
            .iter()
            .map(|field| {
                let rust_name = &field.rust_name;
                let field_name_str = rust_name.to_string();

                let value_expr = match field.redaction {
                    RedactionStrategy::None | RedactionStrategy::Skip => {
                        quote! { format!("{:?}", #rust_name) }
                    }
                    _ => {
                        let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
                        quote! {
                            ::apollo_errors_core::private::redact_value(
                                &#rust_name.to_string(),
                                #strategy_tokens
                            )
                        }
                    }
                };

                quote! {
                    format!("{}: {}", #field_name_str, #value_expr)
                }
            })
            .collect();

        let variant_name = &variant.name;
        if field_debug_items.is_empty() {
            quote! {
                format!("{}", stringify!(#variant_name))
            }
        } else {
            // Generate compile-time string concatenation instead of runtime Vec allocation
            quote! {
                format!("{} {{ {} }}", stringify!(#variant_name), [#(#field_debug_items),*].join(", "))
            }
        }
    });

    let transparent_arms = generate_transparent_match_arms(variants, |_variant, _pattern| {
        quote! { ::apollo_errors_core::Error::to_debug(inner) }
    });

    regular_arms.into_iter().chain(transparent_arms).collect()
}

/// Generate match arms for to_graphql method (returns serde_json::Value)
/// Uses unique variable names to avoid shadowing field bindings.
fn generate_to_graphql_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    let regular_arms = generate_regular_match_arms(variants, |variant, _pattern| {
        let extension_fields = generate_extension_field_values(variant);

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
    });

    let transparent_arms = generate_transparent_match_arms(variants, |_variant, _pattern| {
        quote! { ::apollo_errors_core::Error::to_graphql(inner) }
    });

    regular_arms.into_iter().chain(transparent_arms).collect()
}

/// Generate match arms for to_text method
/// Uses unique variable names to avoid shadowing field bindings.
fn generate_to_text_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    let regular_arms = generate_regular_match_arms(variants, |_variant, _pattern| {
        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                format!("[{}] {}", __code, __message)
            }
        }
    });

    let transparent_arms = generate_transparent_match_arms(variants, |_variant, _pattern| {
        quote! { ::apollo_errors_core::Error::to_text(inner) }
    });

    regular_arms.into_iter().chain(transparent_arms).collect()
}

/// Generate match arms for to_html method
/// Uses unique variable names to avoid shadowing field bindings.
fn generate_to_html_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    let regular_arms = generate_regular_match_arms(variants, |variant, _pattern| {
        // Generate extension fields with redaction for HTML
        let extension_fields = generate_extension_field_html(variant);

        quote! {
            {
                let __code = ::miette::Diagnostic::code(self)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "UNKNOWN_ERROR".to_string());
                let __message = ::std::string::ToString::to_string(self);
                let __help_html = ::miette::Diagnostic::help(self)
                    .map(|h| format!("<p class=\"error-help\">{}</p>", h))
                    .unwrap_or_default();
                let __extensions_html = #extension_fields;
                format!(
                    "<div class=\"error\">\n<h3 class=\"error-code\">{}</h3>\n<p class=\"error-message\">{}</p>\n{}{}\n</div>",
                    __code,
                    __message,
                    __help_html,
                    __extensions_html
                )
            }
        }
    });

    let transparent_arms = generate_transparent_match_arms(variants, |_variant, _pattern| {
        quote! { ::apollo_errors_core::Error::to_html(inner) }
    });

    regular_arms.into_iter().chain(transparent_arms).collect()
}

fn generate_extension_field_html(variant: &RegularVariantDefinition) -> TokenStream {
    let field_items: Vec<_> = variant
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(|field| {
            let rust_name = &field.rust_name;
            let output_name = &field.output_name;

            // Apply redaction
            let value_expr = match field.redaction {
                RedactionStrategy::None | RedactionStrategy::Skip => {
                    quote! { format!("{}", #rust_name) }
                }
                _ => {
                    let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
                    quote! {
                        ::apollo_errors_core::private::redact_value(
                            &#rust_name.to_string(),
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

    if field_items.is_empty() {
        quote! { ::std::string::String::new() }
    } else {
        quote! {
            {
                let mut __fields = Vec::new();
                #(__fields.push(#field_items);)*
                format!("\n<div class=\"error-extensions\">\n{}\n</div>", __fields.join("\n"))
            }
        }
    }
}
