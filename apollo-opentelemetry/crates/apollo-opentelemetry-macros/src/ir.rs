//! Intermediate representation for the `#[traced]` macro.
//!
//! This module defines the IR that bridges parsing and code generation.
//! The IR represents a validated, normalized form of the macro input.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Generics, Ident, ReturnType, Visibility};

/// Intermediate representation of a traced function.
///
/// This struct holds all the information needed to generate the instrumented
/// function, in a form that's independent of the original syntax.
pub struct TracedFn {
    /// Function attributes (e.g., `#[inline]`, `#[doc = "..."]`).
    pub attrs: Vec<syn::Attribute>,
    /// Function visibility (e.g., `pub`, `pub(crate)`).
    pub vis: Visibility,
    /// Whether the function is async.
    pub is_async: bool,
    /// Function name.
    pub name: Ident,
    /// Generic parameters.
    pub generics: Generics,
    /// Function parameters.
    pub inputs: syn::punctuated::Punctuated<syn::FnArg, syn::Token![,]>,
    /// Return type.
    pub output: ReturnType,
    /// Function body.
    pub body: syn::Block,
    /// Span configuration.
    pub span_config: SpanConfig,
}

/// Configuration for the span to be created.
pub struct SpanConfig {
    /// Span name (defaults to function name if None).
    pub name: Option<String>,
    /// Span kind expression.
    pub kind: Option<Expr>,
    /// Span attributes.
    pub attributes: Vec<SpanAttribute>,
}

/// A span attribute with key and value expression.
pub struct SpanAttribute {
    /// The attribute key (literal string).
    pub key: String,
    /// The expression for the value.
    pub value: Expr,
}

impl TracedFn {
    /// Returns the span name, defaulting to the function name if not specified.
    pub fn span_name(&self) -> TokenStream {
        match &self.span_config.name {
            Some(name) => quote! { #name },
            None => {
                let name = self.name.to_string();
                quote! { #name }
            }
        }
    }

    /// Generates the span kind builder chain, if a kind is specified.
    pub fn kind_builder(&self) -> Option<TokenStream> {
        self.span_config.kind.as_ref().map(|kind| {
            quote! { .with_kind(#kind) }
        })
    }

    /// Generates the attributes builder chain, if attributes are specified.
    pub fn attributes_builder(&self) -> TokenStream {
        if self.span_config.attributes.is_empty() {
            return quote! {};
        }

        let attr_exprs: Vec<_> = self
            .span_config
            .attributes
            .iter()
            .map(|attr| {
                let key = &attr.key;
                let value = &attr.value;
                quote! {
                    ::apollo_opentelemetry::__private::opentelemetry::KeyValue::new(
                        #key,
                        ::apollo_opentelemetry::__private::opentelemetry::StringValue::from(
                            (#value).to_string()
                        )
                    )
                }
            })
            .collect();

        quote! {
            .with_attributes([#(#attr_exprs),*])
        }
    }

    /// Generates the function signature.
    pub fn signature(&self) -> TokenStream {
        let asyncness = if self.is_async {
            quote! { async }
        } else {
            quote! {}
        };
        let name = &self.name;
        let generics = &self.generics;
        let inputs = &self.inputs;
        let output = &self.output;
        let where_clause = &generics.where_clause;

        quote! {
            #asyncness fn #name #generics (#inputs) #output #where_clause
        }
    }
}
