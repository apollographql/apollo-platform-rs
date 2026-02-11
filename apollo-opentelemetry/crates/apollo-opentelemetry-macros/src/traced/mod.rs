//! Implementation of the `#[traced]` attribute macro.

mod generate;
mod ir;
mod lower;
mod parse;

use proc_macro2::TokenStream;
use syn::ItemFn;

use generate::generate;
use lower::lower;
use parse::TracedArgs;

pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let args: TracedArgs = syn::parse2(attr)?;
    let func: ItemFn = syn::parse2(item)?;

    let ir = lower(args, func)?;
    Ok(generate(&ir))
}
