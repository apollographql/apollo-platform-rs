//! Macros for the `apollo-opentelemetry` crate.
//! See `apollo-opentelemetry` crate for documentation.
#![doc(hidden)]
#![forbid(unsafe_code)]

use proc_macro::TokenStream;

mod span;
mod traced;

#[proc_macro_attribute]
pub fn traced(attr: TokenStream, item: TokenStream) -> TokenStream {
    traced::expand(attr.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Creates a new span using OpenTelemetry.
///
/// See `apollo_opentelemetry::span!` for full documentation.
#[proc_macro]
pub fn span(input: TokenStream) -> TokenStream {
    span::expand(input.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
