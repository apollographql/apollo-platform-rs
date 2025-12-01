//! Registry entry code generation

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

use crate::ir::{
    ErrorDefinition, FieldDefinition, RedactionStrategy, RegularVariantDefinition,
    TransparentVariantDefinition, VariantDefinition,
};

/// Convert RedactionStrategy to TokenStream for metadata
fn redaction_strategy_tokens(strategy: RedactionStrategy) -> TokenStream {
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

/// Generate field metadata for a single field
fn generate_field_metadata(field: &FieldDefinition) -> TokenStream {
    let rust_name = field.rust_name.to_string();
    let output_name = &field.output_name;
    let ty = &field.ty;
    let ty_str = quote!(#ty).to_string();
    let is_extension = field.is_extension;
    let redaction = redaction_strategy_tokens(field.redaction);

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

/// Generate variant metadata for a single variant
fn generate_variant_metadata(
    variant: &VariantDefinition,
    static_prefix: &str,
) -> (TokenStream, TokenStream) {
    match variant {
        VariantDefinition::Regular(regular) => {
            generate_regular_variant_metadata(regular, static_prefix)
        }
        VariantDefinition::Transparent(transparent) => {
            generate_transparent_variant_metadata(transparent)
        }
    }
}

/// Generate metadata for a regular variant
fn generate_regular_variant_metadata(
    variant: &RegularVariantDefinition,
    static_prefix: &str,
) -> (TokenStream, TokenStream) {
    let variant_name = variant.name.to_string();
    let message = &variant.error_message;
    let code = &variant.diagnostic_code.full_code;
    let http_status = variant.http_status.unwrap_or(500);

    let help = if let Some(h) = &variant.help_text {
        quote! { Some(#h) }
    } else {
        quote! { None }
    };

    let url = if let Some(u) = &variant.url {
        quote! { Some(#u) }
    } else {
        quote! { None }
    };

    let severity = if let Some(s) = &variant.severity {
        quote! { Some(#s) }
    } else {
        quote! { None }
    };

    // Generate field metadata
    let field_metadata: Vec<_> = variant.fields.iter().map(generate_field_metadata).collect();

    // Create a static for the fields array
    let fields_static_name = syn::Ident::new(
        &format!("{}_FIELDS_{}", static_prefix, variant_name.to_uppercase()),
        variant.name.span(),
    );

    let fields_static = quote! {
        static #fields_static_name: &[::apollo_errors_core::FieldMetadata] = &[
            #(#field_metadata),*
        ];
    };

    let variant_metadata = quote! {
        ::apollo_errors_core::VariantMetadata::Regular(
            ::apollo_errors_core::RegularVariantMetadata {
                name: #variant_name,
                message: #message,
                code: #code,
                http_status: #http_status,
                help: #help,
                url: #url,
                severity: #severity,
                fields: #fields_static_name,
            }
        )
    };

    (fields_static, variant_metadata)
}

/// Generate metadata for a transparent variant
fn generate_transparent_variant_metadata(
    variant: &TransparentVariantDefinition,
) -> (TokenStream, TokenStream) {
    let variant_name = variant.name.to_string();
    let inner_type = &variant.inner_type;
    let forward_to = quote!(#inner_type).to_string();

    // Transparent variants don't have field statics
    let fields_static = quote! {};

    let variant_metadata = quote! {
        ::apollo_errors_core::VariantMetadata::Transparent(
            ::apollo_errors_core::TransparentVariantMetadata {
                name: #variant_name,
                forward_to: #forward_to,
            }
        )
    };

    (fields_static, variant_metadata)
}

/// Helper macro to generate downcast attempts for all wrapper types
fn generate_downcast_attempts(name: &syn::Ident, method_name: &str) -> TokenStream {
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

/// Generate the registry entry for this error type
pub fn generate_registry_entry(ir: &ErrorDefinition) -> TokenStream {
    let name = &ir.name;
    let name_str = name.to_string();

    // Create a unique static name based on type name
    let static_prefix = format!("_APOLLO_ERROR_{}", name_str.to_uppercase());
    let static_name = syn::Ident::new(&format!("{static_prefix}_REGISTRY_ENTRY"), name.span());

    // Only generate for non-generic types (generics would need special handling)
    if !ir.generics.params.is_empty() {
        let error_msg = format!(
            "Generic error type `{name_str}` cannot be registered in the global error registry. \
             Consider using a concrete type or removing generic parameters."
        );
        return quote_spanned! {name.span()=>
            compile_error!(#error_msg);
        };
    }

    // Generate variant metadata
    let mut field_statics = Vec::new();
    let mut variant_metadata = Vec::new();

    for variant in &ir.variants {
        let (fields_static, variant_meta) = generate_variant_metadata(variant, &static_prefix);
        field_statics.push(fields_static);
        variant_metadata.push(variant_meta);
    }

    // Create static for variants array
    let variants_static_name = syn::Ident::new(&format!("{static_prefix}_VARIANTS"), name.span());

    // Create static for error metadata
    let metadata_static_name = syn::Ident::new(&format!("{static_prefix}_METADATA"), name.span());

    // Generate function names for render functions (to avoid closure lifetime issues)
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

    let code_prefix = if let Some(p) = &ir.code_prefix {
        quote! { Some(#p) }
    } else {
        quote! { None }
    };

    // Generate downcast bodies for each render function
    let json_body = generate_downcast_attempts(name, "to_json");
    let debug_body = generate_downcast_attempts(name, "to_debug");
    let html_body = generate_downcast_attempts(name, "to_html");
    let graphql_body = generate_downcast_attempts(name, "to_graphql");
    let text_body = generate_downcast_attempts(name, "to_text");
    let http_status_body = generate_downcast_attempts(name, "http_status");

    quote! {
        // Field metadata statics
        #(#field_statics)*

        // Variants array
        static #variants_static_name: &[::apollo_errors_core::VariantMetadata] = &[
            #(#variant_metadata),*
        ];

        // Error metadata
        static #metadata_static_name: ::apollo_errors_core::ErrorMetadata =
            ::apollo_errors_core::ErrorMetadata {
                type_name: #name_str,
                code_prefix: #code_prefix,
                variants: #variants_static_name,
            };

        // Render functions (defined as module-level functions to avoid closure lifetime issues)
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
