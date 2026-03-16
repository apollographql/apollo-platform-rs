//! Code generation for the `span!` macro.
//!
//! Generates OpenTelemetry tracing code from parsed span arguments.

use proc_macro2::TokenStream;
use quote::quote;

use super::parse::{SpanArgs, SpanBody, SpanName};

pub fn generate(args: &SpanArgs) -> TokenStream {
    let tracer = generate_tracer(args.scope.as_ref());
    let span = generate_span_build(args, &tracer);

    match &args.body {
        None => {
            // Return form - just return the span
            span
        }
        Some(body) => {
            // Wrap in closure/async block with context
            generate_with_body(&span, body)
        }
    }
}

/// Generates the tracer acquisition code.
fn generate_tracer(scope: Option<&syn::Expr>) -> TokenStream {
    match scope {
        Some(scope_expr) => {
            quote! {
                {
                    use ::apollo_opentelemetry::__private::opentelemetry::trace::TracerProvider as _;
                    ::apollo_opentelemetry::__private::opentelemetry::global::tracer_provider()
                        .tracer_with_scope((#scope_expr).clone())
                }
            }
        }
        None => {
            quote! {
                {
                    use ::apollo_opentelemetry::__private::opentelemetry::trace::TracerProvider as _;
                    ::apollo_opentelemetry::__private::opentelemetry::global::tracer_provider()
                        .tracer_with_scope(::apollo_opentelemetry::default_instrumentation_scope!().clone())
                }
            }
        }
    }
}

/// Generates the span building code.
fn generate_span_build(args: &SpanArgs, tracer: &TokenStream) -> TokenStream {
    let name_tokens = match &args.name {
        SpanName::Literal(s) => quote! { #s },
        SpanName::Expr(e) => quote! { #e },
    };

    let builder = generate_span_builder(&name_tokens, args.kind.as_ref(), &args.attributes);

    if args.kind.is_none() && args.attributes.is_empty() {
        // start() is more efficient when no builder configuration is needed
        quote! {{
            let __tracer = #tracer;
            ::apollo_opentelemetry::__private::opentelemetry::trace::Tracer::start(
                &__tracer,
                #name_tokens
            )
        }}
    } else {
        quote! {{
            let __tracer = #tracer;
            ::apollo_opentelemetry::__private::opentelemetry::trace::Tracer::build(
                &__tracer,
                #builder
            )
        }}
    }
}

/// Generates the SpanBuilder with optional kind and attributes.
fn generate_span_builder(
    name: &TokenStream,
    kind: Option<&syn::Expr>,
    attributes: &[super::parse::SpanAttribute],
) -> TokenStream {
    let mut builder = quote! {
        ::apollo_opentelemetry::__private::opentelemetry::trace::SpanBuilder::from_name(#name)
    };

    if let Some(kind_expr) = kind {
        builder = quote! { #builder.with_kind(#kind_expr) };
    }

    if !attributes.is_empty() {
        let attr_array = generate_attr_array(attributes);
        builder = quote! {
            #builder.with_attributes(
                #attr_array
                    .into_iter()
                    .filter_map(|(k, v)| v.map(|v| ::apollo_opentelemetry::__private::opentelemetry::KeyValue::new(k, v)))
            )
        };
    }

    builder
}

/// Generates the attribute array with optional value handling.
fn generate_attr_array(attributes: &[super::parse::SpanAttribute]) -> TokenStream {
    let pairs = attributes.iter().map(|attr| {
        let key = &attr.key;
        let value = &attr.value;
        // Parentheses ensure correct precedence when value contains operators like `as`.
        // Without them, `&x as i64` would parse as `(&x) as i64` instead of `&(x as i64)`.
        quote! {
            (#key, ::apollo_opentelemetry::ToValue::to_value(&(#value)))
        }
    });

    quote! { [#(#pairs),*] }
}

/// Generates the body wrapper (closure or async block with context).
fn generate_with_body(span: &TokenStream, body: &SpanBody) -> TokenStream {
    match body {
        SpanBody::Closure { body } => {
            quote! {{
                let __span = #span;
                let __cx = <::apollo_opentelemetry::__private::opentelemetry::Context as ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt>::current_with_span(__span);
                let __guard = __cx.attach();
                #[allow(clippy::redundant_closure_call)]
                let __result = (|| #body)();
                ::apollo_opentelemetry::span_result!(__result);
                __result
            }}
        }
        SpanBody::MoveClosure { body } => {
            quote! {{
                let __span = #span;
                let __cx = <::apollo_opentelemetry::__private::opentelemetry::Context as ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt>::current_with_span(__span);
                let __guard = __cx.attach();
                #[allow(clippy::redundant_closure_call)]
                let __result = (move || #body)();
                ::apollo_opentelemetry::span_result!(__result);
                __result
            }}
        }
        SpanBody::Async { body } => {
            quote! {{
                let __span = #span;
                let __cx = <::apollo_opentelemetry::__private::opentelemetry::Context as ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt>::current_with_span(__span);
                ::apollo_opentelemetry::__private::opentelemetry::trace::FutureExt::with_context(
                    async {
                        let __result = async { #body }.await;
                        ::apollo_opentelemetry::span_result!(__result);
                        __result
                    },
                    __cx,
                )
            }}
        }
        SpanBody::AsyncMove { body } => {
            quote! {{
                let __span = #span;
                let __cx = <::apollo_opentelemetry::__private::opentelemetry::Context as ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt>::current_with_span(__span);
                ::apollo_opentelemetry::__private::opentelemetry::trace::FutureExt::with_context(
                    async move {
                        let __result = async move { #body }.await;
                        ::apollo_opentelemetry::span_result!(__result);
                        __result
                    },
                    __cx,
                )
            }}
        }
    }
}
