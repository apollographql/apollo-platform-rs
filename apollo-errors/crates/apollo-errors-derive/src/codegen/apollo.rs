//! apollo_errors::Error trait implementation generation

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{ErrorDefinition, FieldDefinition, RedactionStrategy, VariantDefinition};

use super::helpers::{build_variant_pattern, generate_match_arms};

/// Convert a RedactionStrategy to its corresponding TokenStream for code generation
fn redaction_strategy_to_tokens(strategy: &RedactionStrategy) -> TokenStream {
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
        RedactionStrategy::Password => quote! { ::apollo_errors_core::RedactionStrategy::Password },
        RedactionStrategy::Email => quote! { ::apollo_errors_core::RedactionStrategy::Email },
        RedactionStrategy::Ip => quote! { ::apollo_errors_core::RedactionStrategy::Ip },
        RedactionStrategy::Url => quote! { ::apollo_errors_core::RedactionStrategy::Url },
    }
}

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
                    ::apollo_errors_core::redact_value(
                        &#rust_name.to_string(),
                        #strategy_tokens
                    )
                ))
            }
        }
    }
}

/// Generate redacted field values for extension fields in a variant
fn generate_extension_field_values(variant: &VariantDefinition) -> Vec<TokenStream> {
    variant
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value_with_redaction)
        .collect()
}

/// Generate the apollo_errors::Error trait implementation
pub fn generate_apollo_error_impl(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let to_json_arms = generate_to_json_arms(&ir.variants);
    let to_debug_arms = generate_to_debug_arms(&ir.variants);
    let to_html_arms = generate_to_html_arms(&ir.variants);
    let to_graphql_arms = generate_to_graphql_arms(&ir.variants);
    let to_text_arms = generate_to_text_arms(&ir.variants);

    // Generate http_status() method
    let http_status_arms = generate_match_arms(&ir.variants, |variant, _pattern| {
        // Default to 500 if not specified
        let status = variant.http_status.unwrap_or(500);
        quote! { #status }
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
                    #(#http_status_arms)*
                }
            }
        }
    }
}

/// Generate match arms for to_json method (returns serde_json::Value)
fn generate_to_json_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let message = &variant.error_message;
            let code = &variant.diagnostic_code.full_code;
            let pattern = build_variant_pattern(variant);

            let field_values = generate_extension_field_values(variant);

            if field_values.is_empty() {
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::result::Result::Ok(serde_json::json!({
                            "error": #code,
                            "message": #message
                        }))
                    }
                }
            } else {
                quote! {
                    Self::#variant_name #pattern => {
                        let mut obj = serde_json::json!({
                            "error": #code,
                            "message": #message
                        });
                        if let serde_json::Value::Object(ref mut map) = obj {
                            #(
                                let (key, value) = #field_values;
                                map.insert(key.to_string(), value);
                            )*
                        }
                        ::std::result::Result::Ok(obj)
                    }
                }
            }
        })
        .collect()
}

/// Generate match arms for to_debug method
fn generate_to_debug_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let pattern = build_variant_pattern(variant);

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
                                ::apollo_errors_core::redact_value(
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

            if field_debug_items.is_empty() {
                quote! {
                    Self::#variant_name #pattern => {
                        format!("{}", stringify!(#variant_name))
                    }
                }
            } else {
                // Generate compile-time string concatenation instead of runtime Vec allocation
                quote! {
                    Self::#variant_name #pattern => {
                        format!("{} {{ {} }}", stringify!(#variant_name), [#(#field_debug_items),*].join(", "))
                    }
                }
            }
        })
        .collect()
}

/// Generate match arms for to_graphql method (returns serde_json::Value)
fn generate_to_graphql_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let message = &variant.error_message;
            let code = &variant.diagnostic_code.full_code;
            let pattern = build_variant_pattern(variant);

            let extension_fields = generate_extension_field_values(variant);

            if extension_fields.is_empty() {
                quote! {
                    Self::#variant_name #pattern => {
                        ::std::result::Result::Ok(serde_json::json!({
                            "message": #message,
                            "extensions": {
                                "code": #code
                            }
                        }))
                    }
                }
            } else {
                quote! {
                    Self::#variant_name #pattern => {
                        let mut extensions = serde_json::json!({
                            "code": #code
                        });
                        if let serde_json::Value::Object(ref mut map) = extensions {
                            #(
                                let (key, value) = #extension_fields;
                                map.insert(key.to_string(), value);
                            )*
                        }
                        ::std::result::Result::Ok(serde_json::json!({
                            "message": #message,
                            "extensions": extensions
                        }))
                    }
                }
            }
        })
        .collect()
}

/// Generate match arms for to_text method
fn generate_to_text_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let message = &variant.error_message;
            let code = &variant.diagnostic_code.full_code;
            let pattern = build_variant_pattern(variant);

            quote! {
                Self::#variant_name #pattern => {
                    format!("[{}] {}", #code, #message)
                }
            }
        })
        .collect()
}

/// Generate match arms for to_html method
fn generate_to_html_arms(variants: &[VariantDefinition]) -> Vec<TokenStream> {
    variants
        .iter()
        .map(|variant| {
            let variant_name = &variant.name;
            let message = &variant.error_message;
            let code = &variant.diagnostic_code.full_code;
            let pattern = build_variant_pattern(variant);

            // Generate help section at runtime
            let help_section = if let Some(help) = &variant.help_text {
                quote! {
                    format!("<p class=\"error-help\">{}</p>", #help)
                }
            } else {
                quote! {
                    ::std::string::String::new()
                }
            };

            // Generate extension fields with redaction for HTML
            let extension_fields = generate_extension_field_html(variant);

            quote! {
                Self::#variant_name #pattern => {
                    let help_html = #help_section;
                    let extensions_html = #extension_fields;
                    format!(
                        "<div class=\"error\">\n<h3 class=\"error-code\">{}</h3>\n<p class=\"error-message\">{}</p>\n{}{}\n</div>",
                        #code,
                        #message,
                        help_html,
                        extensions_html
                    )
                }
            }
        })
        .collect()
}

fn generate_extension_field_html(variant: &VariantDefinition) -> TokenStream {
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
                        ::apollo_errors_core::redact_value(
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
                let mut fields = Vec::new();
                #(fields.push(#field_items);)*
                format!("\n<div class=\"error-extensions\">\n{}\n</div>", fields.join("\n"))
            }
        }
    }
}
