//! Intermediate representation for the `#[traced]` macro.
//!
//! This module defines the IR that bridges parsing and code generation.
//! The IR represents a validated, normalized form of the macro input.

use syn::{Expr, Generics, Ident, ReturnType, Visibility};

/// Intermediate representation of a traced function.
pub struct TracedFn {
    /// Function attributes (e.g., `#[inline]`, `#[doc = "..."]`).
    pub attrs: Vec<syn::Attribute>,
    /// Function visibility (e.g., `pub`, `pub(crate)`).
    pub vis: Visibility,
    /// `async` token, if present.
    pub async_token: Option<syn::Token![async]>,
    /// Function name.
    pub name: Ident,
    /// Generic parameters.
    pub generics: Generics,
    /// Function parameters (with #[attr] annotations removed).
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
    /// Instrumentation scope expression (defaults to `default_instrumentation_scope!()` if None).
    pub scope: Option<Expr>,
    /// Span name (defaults to function name if None).
    pub name: Option<String>,
    /// Span kind expression.
    pub kind: Option<Expr>,
    /// Span attributes extracted from parameters via `#[attr]`.
    pub param_attributes: Vec<ParamAttribute>,
    /// Manual span attributes specified in the macro arguments.
    pub manual_attributes: Vec<ManualAttribute>,
}

/// A span attribute extracted from a parameter annotation.
pub struct ParamAttribute {
    /// The attribute key (literal string).
    pub key: String,
    /// The parameter identifier to use as the value.
    pub param_ident: Ident,
}

/// A manually specified span attribute with an expression value.
pub struct ManualAttribute {
    /// The attribute key (literal string).
    pub key: String,
    /// The attribute value expression.
    pub value: Expr,
}
