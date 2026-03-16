//! Parsing for `span!` macro arguments.
//!
//! Supports flexible syntax:
//! - `span!("name")`
//! - `span!("name", parent: &cx)`
//! - `span!("name", kind: SpanKind::Server)`
//! - `span!("name", "key" = value)`
//! - `span!("name", parent: &cx, kind: K, "key" = value, || body)`
//! - `span!("name", async { body })`
//! - `span!(scope, "name", ...)` - explicit scope expression
//! - `span!(name_expr, ...)` - dynamic name expression

use proc_macro2::TokenStream;
use syn::{
    Expr, Ident, LitStr, Token,
    parse::{Parse, ParseStream},
    token,
};

/// Parsed arguments from `span!(...)`.
#[derive(Debug)]
pub struct SpanArgs {
    /// Custom instrumentation scope expression (defaults to `default_instrumentation_scope!()`).
    pub scope: Option<Expr>,
    /// Span name - either a literal or an expression.
    pub name: SpanName,
    /// Parent context expression.
    pub parent: Option<Expr>,
    /// Span kind expression (e.g., `SpanKind::Server`).
    pub kind: Option<Expr>,
    /// Span attributes (key-value pairs).
    pub attributes: Vec<SpanAttribute>,
    /// Optional body (closure or async block).
    pub body: Option<SpanBody>,
}

/// Span name - can be a literal string or a dynamic expression.
#[derive(Debug)]
pub enum SpanName {
    Literal(String),
    Expr(Expr),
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
    /// `|| expr` or `|| { ... }`
    Closure { body: Expr },
    /// `move || expr` or `move || { ... }`
    MoveClosure { body: Expr },
    /// `async { ... }`
    Async { body: TokenStream },
    /// `async move { ... }`
    AsyncMove { body: TokenStream },
}

impl Parse for SpanArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = SpanArgs {
            scope: None,
            name: SpanName::Literal(String::new()), // placeholder
            parent: None,
            kind: None,
            attributes: Vec::new(),
            body: None,
        };

        // First, determine if we have a scope or just a name
        // Scope is present if: first token is an expression that's NOT a string literal,
        // AND there's a comma followed by something that looks like a name

        let (scope, name) = parse_scope_and_name(input)?;
        args.scope = scope;
        args.name = name;

        // Parse remaining comma-separated items
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;

            if input.is_empty() {
                break;
            }

            // Check for body forms first (they terminate parsing)
            if input.peek(Token![||]) {
                // Closure: || expr
                input.parse::<Token![||]>()?;
                let body: Expr = input.parse()?;
                args.body = Some(SpanBody::Closure { body });
                break;
            }

            if input.peek(Token![move]) && input.peek2(Token![||]) {
                // Move closure: move || expr
                input.parse::<Token![move]>()?;
                input.parse::<Token![||]>()?;
                let body: Expr = input.parse()?;
                args.body = Some(SpanBody::MoveClosure { body });
                break;
            }

            if input.peek(Token![async]) {
                input.parse::<Token![async]>()?;

                let is_move = if input.peek(Token![move]) {
                    input.parse::<Token![move]>()?;
                    true
                } else {
                    false
                };

                // Parse the braced block content
                let content;
                syn::braced!(content in input);
                let body: TokenStream = content.parse()?;

                args.body = if is_move {
                    Some(SpanBody::AsyncMove { body })
                } else {
                    Some(SpanBody::Async { body })
                };
                break;
            }

            // Check for named options
            if input.peek(Ident) {
                let ident: Ident = input.parse()?;
                let ident_str = ident.to_string();

                match ident_str.as_str() {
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
                                "unexpected identifier `{ident}`, expected `parent`, `kind`, or a string literal attribute"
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
                "expected `parent:`, `kind:`, `\"key\" = value`, `||`, `move ||`, `async { }`, or `async move { }`",
            ));
        }

        Ok(args)
    }
}

/// Parses the optional scope and required name from the beginning of the input.
///
/// Returns (scope, name) where scope is Some if an explicit scope was provided.
fn parse_scope_and_name(input: ParseStream) -> syn::Result<(Option<Expr>, SpanName)> {
    // Case 1: String literal - it's the name (no scope)
    if input.peek(LitStr) {
        let lit: LitStr = input.parse()?;
        return Ok((None, SpanName::Literal(lit.value())));
    }

    // Case 2: Expression - could be scope or dynamic name
    // We need to look ahead to determine which:
    // - If followed by `, "string"` -> it's a scope, string is name
    // - If followed by `, ("expr")` -> it's a scope, expr in parens is name
    // - Otherwise -> it's a dynamic name expression

    // Parse the first expression
    let first_expr: Expr = input.parse()?;

    // Check if there's a comma followed by a string literal (scope case)
    if input.peek(Token![,]) {
        // Look ahead: is there a string literal after the comma?
        let lookahead = input.fork();
        lookahead.parse::<Token![,]>()?;

        if lookahead.peek(LitStr) {
            // Could be scope + name OR dynamic-name + attribute
            // Look further: if string is followed by `=`, it's an attribute
            let _lit: LitStr = lookahead.parse()?;
            if lookahead.peek(Token![=]) {
                // It's "key" = value (attribute), so first_expr is the dynamic name
                return Ok((None, SpanName::Expr(first_expr)));
            }
            // It's scope, string-name
            input.parse::<Token![,]>()?;
            let name_lit: LitStr = input.parse()?;
            return Ok((Some(first_expr), SpanName::Literal(name_lit.value())));
        }

        if lookahead.peek(token::Paren) {
            // It's scope, (name-expr)
            input.parse::<Token![,]>()?;
            let content;
            syn::parenthesized!(content in input);
            let name_expr: Expr = content.parse()?;
            return Ok((Some(first_expr), SpanName::Expr(name_expr)));
        }

        // Not followed by string or paren - first_expr is the dynamic name
        return Ok((None, SpanName::Expr(first_expr)));
    }

    // No comma - first_expr is the name (return-form span with just a name)
    Ok((None, SpanName::Expr(first_expr)))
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
                .contains("unexpected identifier `foo`, expected `parent`, `kind`, or a string literal attribute"),
            "got: {err}"
        );
    }

    #[test]
    fn unexpected_token_gives_helpful_error() {
        let err = parse(quote::quote! { "name", 123 }).unwrap_err();
        assert!(err.to_string().contains("expected `parent:`"), "got: {err}");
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
        assert!(matches!(args.name, SpanName::Literal(s) if s == "simple"));
        assert!(args.scope.is_none());
        assert!(args.parent.is_none());
        assert!(args.kind.is_none());
        assert!(args.attributes.is_empty());
        assert!(args.body.is_none());
    }

    #[test]
    fn parses_name_with_parent() {
        let args = parse(quote::quote! { "name", parent: &cx }).unwrap();
        assert!(matches!(args.name, SpanName::Literal(s) if s == "name"));
        assert!(args.parent.is_some());
    }

    #[test]
    fn parses_name_with_kind() {
        let args = parse(quote::quote! { "name", kind: SpanKind::Server }).unwrap();
        assert!(matches!(args.name, SpanName::Literal(s) if s == "name"));
        assert!(args.kind.is_some());
    }

    #[test]
    fn parses_name_with_attribute() {
        let args = parse(quote::quote! { "name", "key" = "value" }).unwrap();
        assert!(matches!(args.name, SpanName::Literal(s) if s == "name"));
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
        assert!(matches!(args.name, SpanName::Expr(_)));
        assert!(args.scope.is_none());
    }

    #[test]
    fn parses_dynamic_name_with_attribute() {
        // This tests the lookahead logic that distinguishes "key" = value from scope, "name"
        let args = parse(quote::quote! { name_var, "key" = "value" }).unwrap();
        assert!(matches!(args.name, SpanName::Expr(_)));
        assert!(args.scope.is_none());
        assert_eq!(args.attributes.len(), 1);
    }

    #[test]
    fn parses_scope_and_literal_name() {
        let args = parse(quote::quote! { scope_expr, "name" }).unwrap();
        assert!(args.scope.is_some());
        assert!(matches!(args.name, SpanName::Literal(s) if s == "name"));
    }

    #[test]
    fn parses_scope_and_expr_name_in_parens() {
        let args = parse(quote::quote! { scope_expr, (name_expr) }).unwrap();
        assert!(args.scope.is_some());
        assert!(matches!(args.name, SpanName::Expr(_)));
    }

    #[test]
    fn parses_closure_body() {
        let args = parse(quote::quote! { "name", || { work() } }).unwrap();
        assert!(matches!(args.body, Some(SpanBody::Closure { .. })));
    }

    #[test]
    fn parses_move_closure_body() {
        let args = parse(quote::quote! { "name", move || { work() } }).unwrap();
        assert!(matches!(args.body, Some(SpanBody::MoveClosure { .. })));
    }

    #[test]
    fn parses_async_body() {
        let args = parse(quote::quote! { "name", async { work().await } }).unwrap();
        assert!(matches!(args.body, Some(SpanBody::Async { .. })));
    }

    #[test]
    fn parses_async_move_body() {
        let args = parse(quote::quote! { "name", async move { work().await } }).unwrap();
        assert!(matches!(args.body, Some(SpanBody::AsyncMove { .. })));
    }

    #[test]
    fn parses_full_syntax() {
        let args = parse(quote::quote! {
            scope,
            "operation",
            parent: &parent_cx,
            kind: SpanKind::Server,
            "http.method" = "GET",
            "http.url" = url,
            async move { handle_request().await }
        })
        .unwrap();

        assert!(args.scope.is_some());
        assert!(matches!(args.name, SpanName::Literal(s) if s == "operation"));
        assert!(args.parent.is_some());
        assert!(args.kind.is_some());
        assert_eq!(args.attributes.len(), 2);
        assert!(matches!(args.body, Some(SpanBody::AsyncMove { .. })));
    }

    #[test]
    fn allows_trailing_comma() {
        let args = parse(quote::quote! { "name", "key" = "value", }).unwrap();
        assert_eq!(args.attributes.len(), 1);
    }
}
