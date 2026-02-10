//! Code generation from intermediate representation.
//!
//! Generates code that uses the `span!` macro from `apollo-opentelemetry`.

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::{ManualAttribute, ParamAttribute, TracedFn};

pub fn generate(ir: &TracedFn) -> TokenStream {
    if ir.is_async {
        generate_async(ir)
    } else {
        generate_sync(ir)
    }
}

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

    if is_async {
        quote! {
            ::apollo_opentelemetry::span!(#tracer_tokens #span_name, #kind_tokens #attr_tokens async #body).await
        }
    } else {
        quote! {
            ::apollo_opentelemetry::span!(#tracer_tokens #span_name, #kind_tokens #attr_tokens #body)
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

    manual_pairs.chain(param_pairs).collect()
}
