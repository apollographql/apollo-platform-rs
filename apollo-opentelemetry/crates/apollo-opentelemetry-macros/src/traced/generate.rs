//! Code generation from intermediate representation.
//!
//! Generates code that uses the `span!` macro from `apollo-opentelemetry`.

use proc_macro2::{TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::ReturnType;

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

    let body = typed_body(ir);
    let kind = &ir.span_config.kind;
    let scope = &ir.span_config.scope;
    let async_token = &ir.async_token;

    let attr_pairs = build_attr_pairs(
        &ir.span_config.param_attributes,
        &ir.span_config.manual_attributes,
    );

    let scope_tokens = match scope {
        Some(s) => quote! { scope: #s, },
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

    // For sync: use closure syntax || { body }
    // For async: use async block syntax async { body }
    if async_token.is_some() {
        quote! {
            ::apollo_opentelemetry::span!(#span_name, #scope_tokens #kind_tokens #attr_tokens async #body).await
        }
    } else {
        quote! {
            ::apollo_opentelemetry::span!(#span_name, #scope_tokens #kind_tokens #attr_tokens || #body)
        }
    }
}

/// Binds the function body to the declared return type.
///
/// `span!` picks the span status from the body's result type. In a body such as `Ok(42)` the
/// error type would otherwise only be inferred from the function signature after that choice is
/// made, and an error type without `Display` would then fail to compile.
///
/// A return type containing `impl Trait` or `!` cannot annotate a `let`, so it is left to inference.
fn typed_body(ir: &TracedFn) -> TokenStream {
    let body = &ir.body;
    match &ir.output {
        ReturnType::Type(_, ty) if can_annotate_let(ty.to_token_stream()) => quote! {{
            let __traced_result: #ty = #body;
            __traced_result
        }},
        _ => quote! { #body },
    }
}

fn can_annotate_let(ty: TokenStream) -> bool {
    ty.into_iter().all(|token| match token {
        TokenTree::Ident(ident) => ident != "impl",
        TokenTree::Punct(punct) => punct.as_char() != '!',
        TokenTree::Group(group) => can_annotate_let(group.stream()),
        TokenTree::Literal(_) => true,
    })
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
