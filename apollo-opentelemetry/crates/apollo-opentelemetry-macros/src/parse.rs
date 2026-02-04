//! Parsing for `#[traced]` attribute arguments.
//!
//! Supports the same syntax as the `span!` macro:
//! - `#[traced]` - defaults to function name
//! - `#[traced("span-name")]`
//! - `#[traced("span-name", kind: SpanKind::Server)]`
//! - `#[traced("span-name", "key" = value)]`
//! - `#[traced("tracer-name", "span-name")]`
//! - `#[traced("tracer-name", "span-name", kind: SpanKind::X, "key" = value)]`

use syn::{
    Expr, LitStr, Token,
    parse::{Parse, ParseStream},
};

/// Parsed arguments from `#[traced(...)]`.
#[derive(Debug, Default)]
pub struct TracedArgs {
    /// Custom tracer name (defaults to `CARGO_PKG_NAME`).
    pub tracer: Option<String>,
    /// Custom span name (defaults to function name).
    pub name: Option<String>,
    /// Span kind expression (e.g., `SpanKind::Server`).
    pub kind: Option<Expr>,
    /// Manual span attributes (key-value pairs).
    pub attributes: Vec<ManualAttribute>,
}

/// A manually specified span attribute.
#[derive(Debug)]
pub struct ManualAttribute {
    /// The attribute key (string literal).
    pub key: String,
    /// The attribute value expression.
    pub value: Expr,
}

impl Parse for TracedArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = TracedArgs::default();

        if input.is_empty() {
            return Ok(args);
        }

        // Check if first token is a string literal (span name or tracer name)
        if input.peek(LitStr) {
            let first: LitStr = input.parse()?;

            // Check if there's a comma followed by another string literal
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;

                // Look ahead: is it "string" followed by "=" (attribute) or just "string" (span name)?
                if input.peek(LitStr) && !input.peek2(Token![=]) {
                    // Second string literal NOT followed by "=" means:
                    // first is tracer name, second is span name
                    args.tracer = Some(first.value());
                    let second: LitStr = input.parse()?;
                    args.name = Some(second.value());

                    // Parse remaining items after comma
                    if input.peek(Token![,]) {
                        input.parse::<Token![,]>()?;
                        parse_remaining_items(input, &mut args)?;
                    }
                } else {
                    // Either not a string literal, or string literal followed by "=" (attribute)
                    // First was span name, parse remaining items
                    args.name = Some(first.value());
                    parse_remaining_items(input, &mut args)?;
                }
            } else {
                // Just a span name, no more items
                args.name = Some(first.value());
            }
        } else {
            // No leading string literal, parse as kind or error
            parse_remaining_items(input, &mut args)?;
        }

        Ok(args)
    }
}

/// Parses the remaining items after the span name(s).
/// Items can be `kind: <expr>` or `"key" = <expr>`.
fn parse_remaining_items(input: ParseStream, args: &mut TracedArgs) -> syn::Result<()> {
    loop {
        if input.is_empty() {
            break;
        }

        // Check for `kind: <expr>`
        if input.peek(syn::Ident) {
            let ident: syn::Ident = input.parse()?;
            if ident == "kind" {
                input.parse::<Token![:]>()?;
                let expr: Expr = input.parse()?;
                args.kind = Some(expr);
            } else {
                return Err(syn::Error::new(
                    ident.span(),
                    format!("unexpected identifier `{ident}`, expected `kind` or a string literal"),
                ));
            }
        }
        // Check for `"key" = <expr>`
        else if input.peek(LitStr) {
            let key: LitStr = input.parse()?;
            input.parse::<Token![=]>()?;
            let value: Expr = input.parse()?;
            args.attributes.push(ManualAttribute {
                key: key.value(),
                value,
            });
        } else {
            return Err(input.error("expected `kind:` or `\"key\" = value`"));
        }

        // Check for comma to continue
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        } else {
            break;
        }
    }

    Ok(())
}
