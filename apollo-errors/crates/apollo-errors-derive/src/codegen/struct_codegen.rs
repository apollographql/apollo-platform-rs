//! Code generation for struct errors
//!
//! Struct errors are simpler than enum errors since there's only one "variant".

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{FieldDefinition, RedactionStrategy, StructDefinition};

/// Generate all trait implementations for a struct error
pub fn generate_struct_impl(ir: &StructDefinition) -> TokenStream {
    let debug_impl = generate_debug_impl(ir);
    let display_impl = generate_display_impl(ir);
    let error_impl = generate_error_impl(ir);
    let diagnostic_impl = generate_diagnostic_impl(ir);
    let apollo_impl = generate_apollo_impl(ir);
    let registry_entry = generate_registry_entry(ir);

    quote! {
        #debug_impl
        #display_impl
        #error_impl
        #diagnostic_impl
        #apollo_impl
        #registry_entry
    }
}

// === Helper functions ===

/// Convert RedactionStrategy to tokens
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
        RedactionStrategy::Password => {
            quote! { ::apollo_errors_core::RedactionStrategy::Password }
        }
        RedactionStrategy::Email => quote! { ::apollo_errors_core::RedactionStrategy::Email },
        RedactionStrategy::Ip => quote! { ::apollo_errors_core::RedactionStrategy::Ip },
        RedactionStrategy::Url => quote! { ::apollo_errors_core::RedactionStrategy::Url },
    }
}

/// Parse a format string to find {field_name} placeholders
fn parse_format_string(format_str: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut chars = format_str.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                continue;
            }

            let mut field_name = String::new();
            while let Some(&ch) = chars.peek() {
                if ch == '}' {
                    chars.next();
                    break;
                } else if ch == ':' {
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

/// Generate field value with redaction for JSON/GraphQL
fn generate_field_value_with_redaction(field: &FieldDefinition) -> TokenStream {
    let rust_name = &field.rust_name;
    let output_name = &field.output_name;

    match field.redaction {
        RedactionStrategy::None | RedactionStrategy::Skip => {
            quote! { (#output_name, serde_json::to_value(&self.#rust_name).unwrap_or(serde_json::Value::Null)) }
        }
        _ => {
            let strategy_tokens = redaction_strategy_to_tokens(&field.redaction);
            quote! {
                (#output_name, serde_json::Value::String(
                    ::apollo_errors_core::redact_value(
                        &self.#rust_name.to_string(),
                        #strategy_tokens
                    )
                ))
            }
        }
    }
}

// === Debug impl ===

fn generate_debug_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let name_str = name.to_string();

    if ir.fields.is_empty() {
        quote! {
            #[automatically_derived]
            impl #impl_generics ::std::fmt::Debug for #name #ty_generics #where_clause {
                fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    f.debug_struct(#name_str).finish()
                }
            }
        }
    } else {
        let field_names: Vec<_> = ir.fields.iter().map(|f| &f.rust_name).collect();
        let field_strs: Vec<_> = ir.fields.iter().map(|f| f.rust_name.to_string()).collect();

        quote! {
            #[automatically_derived]
            impl #impl_generics ::std::fmt::Debug for #name #ty_generics #where_clause {
                fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                    let mut debug_struct = f.debug_struct(#name_str);
                    #(debug_struct.field(#field_strs, &self.#field_names);)*
                    debug_struct.finish()
                }
            }
        }
    }
}

// === Display impl ===

fn generate_display_impl(ir: &StructDefinition) -> TokenStream {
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
                    let #redacted_name = ::apollo_errors_core::redact_value(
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

// === std::error::Error impl ===

fn generate_error_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();

    let source_field = ir.fields.iter().find(|f| f.is_source);

    let source_body = if let Some(field) = source_field {
        let field_name = &field.rust_name;
        quote! {
            ::std::option::Option::Some(&self.#field_name as &(dyn ::std::error::Error + 'static))
        }
    } else {
        quote! { ::std::option::Option::None }
    };

    quote! {
        #[automatically_derived]
        impl #impl_generics ::std::error::Error for #name #ty_generics #where_clause {
            fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
                #source_body
            }
        }
    }
}

// === miette::Diagnostic impl ===

fn generate_diagnostic_impl(ir: &StructDefinition) -> TokenStream {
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

// === apollo_errors::Error impl ===

fn generate_apollo_impl(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let (impl_generics, ty_generics, where_clause) = ir.generics.split_for_impl();
    let message = &ir.error_message;
    let code = &ir.diagnostic_code.full_code;
    let http_status = ir.http_status.unwrap_or(500);

    // Generate extension field values
    let extension_fields: Vec<_> = ir
        .fields
        .iter()
        .filter(|f| f.is_extension)
        .map(generate_field_value_with_redaction)
        .collect();

    // to_json
    let to_json_body = if extension_fields.is_empty() {
        quote! {
            ::std::result::Result::Ok(serde_json::json!({
                "error": #code,
                "message": #message
            }))
        }
    } else {
        quote! {
            let mut obj = serde_json::json!({
                "error": #code,
                "message": #message
            });
            if let serde_json::Value::Object(ref mut map) = obj {
                #(
                    let (key, value) = #extension_fields;
                    map.insert(key.to_string(), value);
                )*
            }
            ::std::result::Result::Ok(obj)
        }
    };

    // to_graphql
    let to_graphql_body = if extension_fields.is_empty() {
        quote! {
            ::std::result::Result::Ok(serde_json::json!({
                "message": #message,
                "extensions": {
                    "code": #code
                }
            }))
        }
    } else {
        let extension_fields2: Vec<_> = ir
            .fields
            .iter()
            .filter(|f| f.is_extension)
            .map(generate_field_value_with_redaction)
            .collect();
        quote! {
            let mut extensions = serde_json::json!({
                "code": #code
            });
            if let serde_json::Value::Object(ref mut map) = extensions {
                #(
                    let (key, value) = #extension_fields2;
                    map.insert(key.to_string(), value);
                )*
            }
            ::std::result::Result::Ok(serde_json::json!({
                "message": #message,
                "extensions": extensions
            }))
        }
    };

    // to_debug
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
                        ::apollo_errors_core::redact_value(
                            &self.#rust_name.to_string(),
                            #strategy_tokens
                        )
                    }
                }
            };

            quote! { format!("{}: {}", #field_name_str, #value_expr) }
        })
        .collect();

    let name_str = name.to_string();
    let to_debug_body = if field_debug_items.is_empty() {
        quote! { #name_str.to_string() }
    } else {
        quote! {
            format!("{} {{ {} }}", #name_str, [#(#field_debug_items),*].join(", "))
        }
    };

    // to_text
    let to_text_body = quote! {
        format!("[{}] {}", #code, #message)
    };

    // to_html
    let help_section = if let Some(help) = &ir.help_text {
        quote! { format!("<p class=\"error-help\">{}</p>", #help) }
    } else {
        quote! { ::std::string::String::new() }
    };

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
                        ::apollo_errors_core::redact_value(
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
                let mut fields = Vec::new();
                #(fields.push(#html_field_items);)*
                format!("\n<div class=\"error-extensions\">\n{}\n</div>", fields.join("\n"))
            }
        }
    };

    let to_html_body = quote! {
        let help_html = #help_section;
        let extensions_html = #extensions_html;
        format!(
            "<div class=\"error\">\n<h3 class=\"error-code\">{}</h3>\n<p class=\"error-message\">{}</p>\n{}{}\n</div>",
            #code,
            #message,
            help_html,
            extensions_html
        )
    };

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

// === Registry entry ===

fn generate_registry_entry(ir: &StructDefinition) -> TokenStream {
    let name = &ir.name;
    let name_str = name.to_string();
    let message = &ir.error_message;
    let code = &ir.diagnostic_code.full_code;
    let http_status = ir.http_status.unwrap_or(500);

    // Create unique static names
    let static_prefix = format!("_APOLLO_ERROR_{}", name_str.to_uppercase());
    let static_name = syn::Ident::new(&format!("{static_prefix}_REGISTRY_ENTRY"), name.span());
    let fields_static_name = syn::Ident::new(&format!("{static_prefix}_FIELDS"), name.span());
    let variants_static_name = syn::Ident::new(&format!("{static_prefix}_VARIANTS"), name.span());
    let metadata_static_name = syn::Ident::new(&format!("{static_prefix}_METADATA"), name.span());

    // Generate field metadata
    let field_metadata: Vec<_> = ir
        .fields
        .iter()
        .map(|field| {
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
        })
        .collect();

    let help = if let Some(h) = &ir.help_text {
        quote! { Some(#h) }
    } else {
        quote! { None }
    };

    let url = if let Some(u) = &ir.url {
        quote! { Some(#u) }
    } else {
        quote! { None }
    };

    let severity = if let Some(s) = &ir.severity {
        quote! { Some(#s) }
    } else {
        quote! { None }
    };

    let code_prefix = if let Some(p) = &ir.code_prefix {
        quote! { Some(#p) }
    } else {
        quote! { None }
    };

    // Generate render function names
    let render_json_fn = syn::Ident::new(
        &format!("{}_render_json", static_prefix.to_lowercase()),
        name.span(),
    );
    let render_debug_fn = syn::Ident::new(
        &format!("{}_render_debug", static_prefix.to_lowercase()),
        name.span(),
    );
    let render_html_fn = syn::Ident::new(
        &format!("{}_render_html", static_prefix.to_lowercase()),
        name.span(),
    );
    let render_graphql_fn = syn::Ident::new(
        &format!("{}_render_graphql", static_prefix.to_lowercase()),
        name.span(),
    );
    let render_text_fn = syn::Ident::new(
        &format!("{}_render_text", static_prefix.to_lowercase()),
        name.span(),
    );
    let http_status_fn = syn::Ident::new(
        &format!("{}_http_status", static_prefix.to_lowercase()),
        name.span(),
    );

    // Generate downcast bodies
    let downcast_body = |method: &str| {
        let method_ident = syn::Ident::new(method, name.span());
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
    };

    let json_body = downcast_body("to_json");
    let debug_body = downcast_body("to_debug");
    let html_body = downcast_body("to_html");
    let graphql_body = downcast_body("to_graphql");
    let text_body = downcast_body("to_text");
    let http_status_body = downcast_body("http_status");

    quote! {
        // Field metadata static
        static #fields_static_name: &[::apollo_errors_core::FieldMetadata] = &[
            #(#field_metadata),*
        ];

        // Variants array (struct has a single implicit variant)
        static #variants_static_name: &[::apollo_errors_core::VariantMetadata] = &[
            ::apollo_errors_core::VariantMetadata::Regular(
                ::apollo_errors_core::RegularVariantMetadata {
                    name: #name_str,
                    message: #message,
                    code: #code,
                    http_status: #http_status,
                    help: #help,
                    url: #url,
                    severity: #severity,
                    fields: #fields_static_name,
                }
            )
        ];

        // Error metadata
        static #metadata_static_name: ::apollo_errors_core::ErrorMetadata =
            ::apollo_errors_core::ErrorMetadata {
                type_name: #name_str,
                code_prefix: #code_prefix,
                variants: #variants_static_name,
            };

        // Render functions
        fn #render_json_fn(error: &(dyn std::error::Error + 'static)) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
            #json_body
        }

        fn #render_debug_fn(error: &(dyn std::error::Error + 'static)) -> Option<String> {
            #debug_body
        }

        fn #render_html_fn(error: &(dyn std::error::Error + 'static)) -> Option<String> {
            #html_body
        }

        fn #render_graphql_fn(error: &(dyn std::error::Error + 'static)) -> Option<::std::result::Result<serde_json::Value, serde_json::Error>> {
            #graphql_body
        }

        fn #render_text_fn(error: &(dyn std::error::Error + 'static)) -> Option<String> {
            #text_body
        }

        fn #http_status_fn(error: &(dyn std::error::Error + 'static)) -> Option<u16> {
            #http_status_body
        }

        #[linkme::distributed_slice(::apollo_errors_core::ERROR_REGISTRY)]
        #[doc(hidden)]
        static #static_name: ::apollo_errors_core::ErrorRegistryEntry =
            ::apollo_errors_core::ErrorRegistryEntry {
                type_id: std::any::TypeId::of::<#name>(),
                type_name: #name_str,
                metadata: &#metadata_static_name,
                render_json: #render_json_fn,
                render_debug: #render_debug_fn,
                render_html: #render_html_fn,
                render_graphql: #render_graphql_fn,
                render_text: #render_text_fn,
                http_status: #http_status_fn,
            };
    }
}
