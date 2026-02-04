//! Entry point for the `#[traced]` attribute macro expansion.

use proc_macro2::TokenStream;
use syn::ItemFn;

use crate::generate::generate;
use crate::lower::lower;
use crate::parse::TracedArgs;

/// Expands the `#[traced]` attribute on a function.
pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let args: TracedArgs = syn::parse2(attr)?;
    let func: ItemFn = syn::parse2(item)?;

    let ir = lower(args, func);
    Ok(generate(&ir))
}
