//! Parsing for `#[traced]` attribute arguments.

use syn::{
    Expr, Ident, LitStr, Token,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
    spanned::Spanned,
};

/// Parsed arguments from `#[traced(...)]`.
#[derive(Debug, Default)]
pub struct TracedArgs {
    /// Custom span name (defaults to function name).
    pub name: Option<LitStr>,
    /// Span kind expression (e.g., `SpanKind::Server`).
    pub kind: Option<Expr>,
}

impl Parse for TracedArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = TracedArgs::default();

        let items = Punctuated::<TracedArg, Token![,]>::parse_terminated(input)?;

        for item in items {
            match item {
                TracedArg::Name(lit) => {
                    if args.name.is_some() {
                        return Err(syn::Error::new(lit.span(), "duplicate `name` argument"));
                    }
                    args.name = Some(lit);
                }
                TracedArg::Kind(expr) => {
                    if args.kind.is_some() {
                        return Err(syn::Error::new(expr.span(), "duplicate `kind` argument"));
                    }
                    args.kind = Some(expr);
                }
            }
        }

        Ok(args)
    }
}

/// A single argument in the `#[traced(...)]` attribute.
enum TracedArg {
    Name(LitStr),
    Kind(Expr),
}

impl Parse for TracedArg {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let ident: Ident = input.parse()?;
        let ident_str = ident.to_string();

        match ident_str.as_str() {
            "name" => {
                input.parse::<Token![=]>()?;
                let lit: LitStr = input.parse()?;
                Ok(TracedArg::Name(lit))
            }
            "kind" => {
                input.parse::<Token![=]>()?;
                let expr: Expr = input.parse()?;
                Ok(TracedArg::Kind(expr))
            }
            _ => Err(syn::Error::new(
                ident.span(),
                format!("unknown argument `{ident_str}`, expected `name` or `kind`"),
            )),
        }
    }
}
