//! `span!` procedural macro implementation.
//!
//! Parses the span macro syntax and generates OpenTelemetry tracing code.

mod generate;
mod parse;

use proc_macro2::TokenStream;

pub fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let args = syn::parse2::<parse::SpanArgs>(input)?;
    Ok(generate::generate(&args))
}
