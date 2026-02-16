//! Code generation from intermediate representation.
//!
//! Generates code that uses the `span!` macro from `apollo-opentelemetry`.

use proc_macro2::TokenStream;
use quote::quote;

use super::ir::{ManualAttribute, ParamAttribute, TracedFn};

pub fn generate(ir: &TracedFn) -> TokenStream {
    let attrs = &ir.attrs;
    let vis = &ir.vis;
    let async_token = &ir.async_token;
    let name = &ir.name;
    let generics = &ir.generics;
    let inputs = &ir.inputs;
    let output = &ir.output;
    let where_clause = &generics.where_clause;

    let span_call = build_span_call(ir);

    quote! {
        #(#attrs)*
        #vis #async_token fn #name #generics (#inputs) #output #where_clause {
            #span_call
        }
    }
}

fn build_span_call(ir: &TracedFn) -> TokenStream {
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
    let async_token = &ir.async_token;

    let attr_pairs = build_attr_pairs(
        &ir.span_config.param_attributes,
        &ir.span_config.manual_attributes,
    );

    let tracer_tokens = match tracer {
        Some(t) => quote! { #t, },
        None => quote! {},
    };

    let kind_tokens = match kind {
        Some(k) => quote! { kind: #k, },
        None => quote! {},
    };

    let attr_tokens = if attr_pairs.is_empty() {
        quote! {}
    } else {
        quote! { #(#attr_pairs),*, }
    };

    // Wrap body to capture result and set span status
    // For sync: use closure so ? returns from closure, not parent
    // For async: use nested async block so ? returns from inner block
    let wrapped_body = if async_token.is_some() {
        quote! {
            {
                let __traced_result = async #body.await;
                ::apollo_opentelemetry::span_result!(__traced_result);
                __traced_result
            }
        }
    } else {
        quote! {
            {
                #[allow(clippy::redundant_closure_call)]
                let __traced_result = (|| #body)();
                ::apollo_opentelemetry::span_result!(__traced_result);
                __traced_result
            }
        }
    };

    let await_token = async_token.map(|_| quote! { .await });

    quote! {
        ::apollo_opentelemetry::span!(#tracer_tokens #span_name, #kind_tokens #attr_tokens #async_token #wrapped_body)#await_token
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
        quote! { #key = #ident }
    });

    let manual_pairs = manual_attrs.iter().map(|a| {
        let key = &a.key;
        let value = &a.value;
        // Pass the expression as-is; span! adds the reference
        quote! { #key = #value }
    });

    manual_pairs.chain(param_pairs).collect()
}
