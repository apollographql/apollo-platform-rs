//! Code generation from intermediate representation.

use proc_macro2::TokenStream;
use quote::quote;

use crate::ir::TracedFn;

/// Generates code for the traced function.
pub fn generate(ir: &TracedFn) -> TokenStream {
    if ir.is_async {
        generate_async(ir)
    } else {
        generate_sync(ir)
    }
}

/// Generates code for synchronous functions.
///
/// Creates a span guard at the start of the function that automatically
/// ends the span when the function returns.
fn generate_sync(ir: &TracedFn) -> TokenStream {
    let attrs = &ir.attrs;
    let vis = &ir.vis;
    let sig = ir.signature();
    let body = &ir.body;

    let span_name = ir.span_name();
    let kind_builder = ir.kind_builder();
    let attributes_builder = ir.attributes_builder();

    quote! {
        #(#attrs)*
        #vis #sig {
            let __span = {
                use ::apollo_opentelemetry::__private::opentelemetry::global;
                use ::apollo_opentelemetry::__private::opentelemetry::trace::{SpanBuilder, Tracer};
                let __tracer = global::tracer(module_path!());
                let __builder = SpanBuilder::from_name(#span_name)
                    #kind_builder
                    #attributes_builder;
                __tracer.build(__builder)
            };
            let __cx = {
                use ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt;
                use ::apollo_opentelemetry::__private::opentelemetry::Context;
                Context::current_with_span(__span)
            };
            let __guard = __cx.attach();
            #body
        }
    }
}

/// Generates code for async functions.
///
/// Wraps the async block with context propagation to ensure the span
/// is properly associated with the async execution.
fn generate_async(ir: &TracedFn) -> TokenStream {
    let attrs = &ir.attrs;
    let vis = &ir.vis;
    let sig = ir.signature();
    let body = &ir.body;

    let span_name = ir.span_name();
    let kind_builder = ir.kind_builder();
    let attributes_builder = ir.attributes_builder();

    quote! {
        #(#attrs)*
        #vis #sig {
            let __span = {
                use ::apollo_opentelemetry::__private::opentelemetry::global;
                use ::apollo_opentelemetry::__private::opentelemetry::trace::{SpanBuilder, Tracer};
                let __tracer = global::tracer(module_path!());
                let __builder = SpanBuilder::from_name(#span_name)
                    #kind_builder
                    #attributes_builder;
                __tracer.build(__builder)
            };
            let __cx = {
                use ::apollo_opentelemetry::__private::opentelemetry::trace::TraceContextExt;
                use ::apollo_opentelemetry::__private::opentelemetry::Context;
                Context::current_with_span(__span)
            };
            use ::apollo_opentelemetry::__private::opentelemetry::trace::FutureExt as _;
            async move #body.with_context(__cx).await
        }
    }
}
