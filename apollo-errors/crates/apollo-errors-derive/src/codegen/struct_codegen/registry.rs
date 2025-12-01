//! Registry entry generation for struct errors

use proc_macro2::TokenStream;
use quote::quote;

use crate::codegen::helpers::redaction_strategy_to_tokens;
use crate::ir::StructDefinition;

/// Generate the registry entry for a struct error
pub fn generate_registry_entry(ir: &StructDefinition) -> TokenStream {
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
