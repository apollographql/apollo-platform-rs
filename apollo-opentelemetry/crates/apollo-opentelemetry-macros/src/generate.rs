//! Code generation from intermediate representation.
//!
//! Generates code that uses the `span!` macro from `apollo-opentelemetry`.

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{ManualAttribute, ParamAttribute, TracedFn};

/// Generates code for the traced function.
pub fn generate(ir: &TracedFn) -> TokenStream {
    if ir.is_async {
        generate_async(ir)
    } else {
        generate_sync(ir)
    }
}

/// Generates code for synchronous functions using the sync block form of span!.
fn generate_sync(ir: &TracedFn) -> TokenStream {
    let attrs = &ir.attrs;
    let vis = &ir.vis;
    let name = &ir.name;
    let generics = &ir.generics;
    let inputs = &ir.inputs;
    let output = &ir.output;
    let where_clause = &generics.where_clause;

    let span_call = build_span_call(ir, false);

    quote! {
        #(#attrs)*
        #vis fn #name #generics (#inputs) #output #where_clause {
            #span_call
        }
    }
}

/// Generates code for async functions using the async block form of span!.
fn generate_async(ir: &TracedFn) -> TokenStream {
    let attrs = &ir.attrs;
    let vis = &ir.vis;
    let name = &ir.name;
    let generics = &ir.generics;
    let inputs = &ir.inputs;
    let output = &ir.output;
    let where_clause = &generics.where_clause;

    let span_call = build_span_call(ir, true);

    quote! {
        #(#attrs)*
        #vis async fn #name #generics (#inputs) #output #where_clause {
            #span_call
        }
    }
}

/// Builds the span! macro invocation based on the IR configuration.
fn build_span_call(ir: &TracedFn, is_async: bool) -> TokenStream {
    let span_name = match &ir.span_config.name {
        Some(name) => quote! { #name },
        None => {
            let name = ir.name.to_string();
            quote! { #name }
        }
    };

    let body = &ir.body;
    let kind = &ir.span_config.kind;
    let tracer = &ir.span_config.tracer;

    // Build combined attribute pairs from both param and manual attributes
    let attr_pairs = build_attr_pairs(
        &ir.span_config.param_attributes,
        &ir.span_config.manual_attributes,
    );
    let has_attrs = !attr_pairs.is_empty();

    // Build the macro call based on what options are present
    match (tracer, kind, has_attrs, is_async) {
        // Default tracer, no kind, no attributes
        (None, None, false, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, #body)
            }
        }
        (None, None, false, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, async #body).await
            }
        }

        // Default tracer, kind only
        (None, Some(kind), false, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, kind: #kind, #body)
            }
        }
        (None, Some(kind), false, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, kind: #kind, async #body).await
            }
        }

        // Default tracer, attributes only
        (None, None, true, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, #(#attr_pairs),*, #body)
            }
        }
        (None, None, true, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, #(#attr_pairs),*, async #body).await
            }
        }

        // Default tracer, kind and attributes
        (None, Some(kind), true, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, kind: #kind, #(#attr_pairs),*, #body)
            }
        }
        (None, Some(kind), true, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#span_name, kind: #kind, #(#attr_pairs),*, async #body).await
            }
        }

        // Explicit tracer, no kind, no attributes
        (Some(tracer), None, false, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, #body)
            }
        }
        (Some(tracer), None, false, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, async #body).await
            }
        }

        // Explicit tracer, kind only
        (Some(tracer), Some(kind), false, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, kind: #kind, #body)
            }
        }
        (Some(tracer), Some(kind), false, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, kind: #kind, async #body).await
            }
        }

        // Explicit tracer, attributes only
        (Some(tracer), None, true, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, #(#attr_pairs),*, #body)
            }
        }
        (Some(tracer), None, true, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, #(#attr_pairs),*, async #body).await
            }
        }

        // Explicit tracer, kind and attributes
        (Some(tracer), Some(kind), true, false) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, kind: #kind, #(#attr_pairs),*, #body)
            }
        }
        (Some(tracer), Some(kind), true, true) => {
            quote! {
                ::apollo_opentelemetry::span!(#tracer, #span_name, kind: #kind, #(#attr_pairs),*, async #body).await
            }
        }
    }
}

/// Builds attribute key-value pairs from both parameter and manual attributes.
///
/// The span! macro calls `IntoValue::into_value(&$value)`, so:
/// - Manual attributes: pass the expression as-is (span! adds the reference)
/// - Parameter attributes: pass as `&#ident` because the span! reference applies
///   to the whole expression, and we need to reference the parameter to avoid moving
fn build_attr_pairs(
    param_attrs: &[ParamAttribute],
    manual_attrs: &[ManualAttribute],
) -> Vec<TokenStream> {
    let param_pairs = param_attrs.iter().map(|a| {
        let key = &a.key;
        let ident = &a.param_ident;
        // Take a reference to avoid moving the parameter
        // span! will add another & but we implement &&T for all T
        quote! { #key = &#ident }
    });

    let manual_pairs = manual_attrs.iter().map(|a| {
        let key = &a.key;
        let value = &a.value;
        // Pass the expression as-is; span! adds the reference
        quote! { #key = #value }
    });

    // Manual attributes come first, then parameter attributes
    manual_pairs.chain(param_pairs).collect()
}
