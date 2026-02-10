//! Macros for the `apollo-opentelemetry` crate.
//! See `apollo-opentelemetry` crate for documentation.
#![doc(hidden)]
#![forbid(unsafe_code)]
use proc_macro::TokenStream;

mod generate;
mod ir;
mod lower;
mod parse;
mod traced;

#[proc_macro_attribute]
pub fn traced(attr: TokenStream, item: TokenStream) -> TokenStream {
    traced::expand(attr.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
