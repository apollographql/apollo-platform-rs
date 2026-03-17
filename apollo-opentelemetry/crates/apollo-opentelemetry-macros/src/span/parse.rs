//! Parsing for `span!` macro arguments.
//!
//! Supports flexible syntax:
//! - `span!("name")`
//! - `span!("name", parent: &cx)`
//! - `span!("name", kind: SpanKind::Server)`
//! - `span!("name", scope: my_scope)`
//! - `span!("name", "key" = value)`
//! - `span!("name", parent: &cx, kind: K, "key" = value, || body)`
//! - `span!("name", async { body })`
//! - `span!(name_expr, ...)` - dynamic name expression

use proc_macro2::TokenStream;
use syn::{
    Expr, Ident, LitStr, Token,
    parse::{Parse, ParseStream},
};

/// Parsed arguments from `span!(...)`.
#[derive(Debug)]
pub struct SpanArgs {
    /// Custom instrumentation scope expression (defaults to `default_instrumentation_scope!()`).
    pub scope: Option<Expr>,
    /// Span name expression (string literal or dynamic expression).
    pub name: Expr,
    /// Parent context expression.
    pub parent: Option<Expr>,
    /// Span kind expression (e.g., `SpanKind::Server`).
    pub kind: Option<Expr>,
    /// Span attributes (key-value pairs).
    pub attributes: Vec<SpanAttribute>,
    /// Optional body (closure or async block).
    pub body: Option<SpanBody>,
}

/// A span attribute key-value pair.
#[derive(Debug)]
pub struct SpanAttribute {
    /// The attribute key (string literal).
    pub key: String,
    /// The attribute value expression.
    pub value: Expr,
}

/// The body of a span (closure or async block).
#[derive(Debug)]
pub enum SpanBody {
    /// `|| expr`, `|| { ... }`, `move || expr`, or `move || { ... }`
    Closure {
        move_token: Option<Token![move]>,
        body: Expr,
    },
    /// `async { ... }` or `async move { ... }`
    Async {
        move_token: Option<Token![move]>,
        body: TokenStream,
    },
}

impl Parse for SpanArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name: Expr = input.parse()?;
        let mut args = SpanArgs {
            scope: None,
            name,
            parent: None,
            kind: None,
            attributes: Vec::new(),
            body: None,
        };

        // Parse remaining comma-separated items
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;

            if input.is_empty() {
                break;
            }

            // Check for body forms first (they terminate parsing)
            if input.peek(Token![||]) || (input.peek(Token![move]) && input.peek2(Token![||])) {
                let move_token = input.parse::<Option<Token![move]>>()?;
                input.parse::<Token![||]>()?;
                let body: Expr = input.parse()?;
                args.body = Some(SpanBody::Closure { move_token, body });
                break;
            }

            if input.peek(Token![async]) {
                input.parse::<Token![async]>()?;
                let move_token = input.parse::<Option<Token![move]>>()?;

                // Parse the braced block content
                let content;
                syn::braced!(content in input);
                let body: TokenStream = content.parse()?;

                args.body = Some(SpanBody::Async { move_token, body });
                break;
            }

            // Check for named options
            if input.peek(Ident) {
                let ident: Ident = input.parse()?;
                let ident_str = ident.to_string();

                match ident_str.as_str() {
                    "scope" => {
                        input.parse::<Token![:]>()?;
                        let expr: Expr = input.parse()?;
                        args.scope = Some(expr);
                    }
                    "parent" => {
                        input.parse::<Token![:]>()?;
                        let expr: Expr = input.parse()?;
                        args.parent = Some(expr);
                    }
                    "kind" => {
                        input.parse::<Token![:]>()?;
                        let expr: Expr = input.parse()?;
                        args.kind = Some(expr);
                    }
                    _ => {
                        return Err(syn::Error::new(
                            ident.span(),
                            format!(
                                "unexpected identifier `{ident}`, expected `scope`, `parent`, `kind`, or a string literal attribute"
                            ),
                        ));
                    }
                }
                continue;
            }

            // Check for attribute: "key" = value
            if input.peek(LitStr) {
                let key: LitStr = input.parse()?;
                input.parse::<Token![=]>()?;
                let value: Expr = input.parse()?;
                args.attributes.push(SpanAttribute {
                    key: key.value(),
                    value,
                });
                continue;
            }

            return Err(input.error(
                "expected `scope:`, `parent:`, `kind:`, `\"key\" = value`, `||`, `move ||`, `async { }`, or `async move { }`",
            ));
        }

        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: proc_macro2::TokenStream) -> syn::Result<SpanArgs> {
        syn::parse2(input)
    }

    // ============ Error message tests ============

    #[test]
    fn unknown_identifier_gives_helpful_error() {
        let err = parse(quote::quote! { "name", foo: bar }).unwrap_err();
        assert!(
            err.to_string()
                .contains("unexpected identifier `foo`, expected `scope`, `parent`, `kind`, or a string literal attribute"),
            "got: {err}"
        );
    }

    #[test]
    fn unexpected_token_gives_helpful_error() {
        let err = parse(quote::quote! { "name", 123 }).unwrap_err();
        assert!(err.to_string().contains("expected `scope:`"), "got: {err}");
    }

    #[test]
    fn missing_equals_in_attribute_gives_error() {
        let err = parse(quote::quote! { "name", "key" }).unwrap_err();
        assert!(err.to_string().contains("expected `=`"), "got: {err}");
    }

    // ============ Successful parse tests ============

    #[test]
    fn parses_simple_name() {
        let args = parse(quote::quote! { "simple" }).unwrap();
        assert!(args.scope.is_none());
        assert!(args.parent.is_none());
        assert!(args.kind.is_none());
        assert!(args.attributes.is_empty());
        assert!(args.body.is_none());
    }

    #[test]
    fn parses_name_with_parent() {
        let args = parse(quote::quote! { "name", parent: &cx }).unwrap();
        assert!(args.parent.is_some());
    }

    #[test]
    fn parses_name_with_kind() {
        let args = parse(quote::quote! { "name", kind: SpanKind::Server }).unwrap();
        assert!(args.kind.is_some());
    }

    #[test]
    fn parses_name_with_attribute() {
        let args = parse(quote::quote! { "name", "key" = "value" }).unwrap();
        assert_eq!(args.attributes.len(), 1);
        assert_eq!(args.attributes[0].key, "key");
    }

    #[test]
    fn parses_name_with_multiple_attributes() {
        let args = parse(quote::quote! { "name", "k1" = v1, "k2" = v2 }).unwrap();
        assert_eq!(args.attributes.len(), 2);
        assert_eq!(args.attributes[0].key, "k1");
        assert_eq!(args.attributes[1].key, "k2");
    }

    #[test]
    fn parses_dynamic_name_expression() {
        let args = parse(quote::quote! { name_var }).unwrap();
        assert!(args.scope.is_none());
    }

    #[test]
    fn parses_dynamic_name_with_attribute() {
        let args = parse(quote::quote! { name_var, "key" = "value" }).unwrap();
        assert!(args.scope.is_none());
        assert_eq!(args.attributes.len(), 1);
    }

    #[test]
    fn parses_scope() {
        let args = parse(quote::quote! { "name", scope: my_scope }).unwrap();
        assert!(args.scope.is_some());
    }

    #[test]
    fn parses_closure_body() {
        let args = parse(quote::quote! { "name", || { work() } }).unwrap();
        assert!(matches!(
            args.body,
            Some(SpanBody::Closure {
                move_token: None,
                ..
            })
        ));
    }

    #[test]
    fn parses_move_closure_body() {
        let args = parse(quote::quote! { "name", move || { work() } }).unwrap();
        assert!(matches!(
            args.body,
            Some(SpanBody::Closure {
                move_token: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn parses_async_body() {
        let args = parse(quote::quote! { "name", async { work().await } }).unwrap();
        assert!(matches!(
            args.body,
            Some(SpanBody::Async {
                move_token: None,
                ..
            })
        ));
    }

    #[test]
    fn parses_async_move_body() {
        let args = parse(quote::quote! { "name", async move { work().await } }).unwrap();
        assert!(matches!(
            args.body,
            Some(SpanBody::Async {
                move_token: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn parses_full_syntax() {
        let args = parse(quote::quote! {
            "operation",
            scope: my_scope,
            parent: &parent_cx,
            kind: SpanKind::Server,
            "http.method" = "GET",
            "http.url" = url,
            async move { handle_request().await }
        })
        .unwrap();

        assert!(args.scope.is_some());
        assert!(args.parent.is_some());
        assert!(args.kind.is_some());
        assert_eq!(args.attributes.len(), 2);
        assert!(matches!(
            args.body,
            Some(SpanBody::Async {
                move_token: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn allows_trailing_comma() {
        let args = parse(quote::quote! { "name", "key" = "value", }).unwrap();
        assert_eq!(args.attributes.len(), 1);
    }
}
