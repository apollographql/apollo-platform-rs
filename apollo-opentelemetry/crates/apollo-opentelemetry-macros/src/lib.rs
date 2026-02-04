//! Proc macros for `apollo-opentelemetry` instrumentation.
//!
//! This crate provides the `#[traced]` attribute macro for automatic
//! function instrumentation with OpenTelemetry spans.

#![forbid(unsafe_code)]

use proc_macro::TokenStream;

mod generate;
mod ir;
mod lower;
mod parse;
mod traced;

/// Instruments a function with an OpenTelemetry span.
///
/// The span is automatically started when the function begins and ended
/// when it returns. Both sync and async functions are supported.
///
/// # Syntax
///
/// The macro uses the same syntax as the `span!` macro:
///
/// ```text
/// #[traced]                                           // defaults to function name
/// #[traced("span-name")]                              // custom span name
/// #[traced("span-name", kind: SpanKind::Server)]      // with span kind
/// #[traced("span-name", "key" = value)]               // with attributes
/// #[traced("tracer-name", "span-name")]               // explicit tracer
/// #[traced("tracer-name", "span-name", kind: SpanKind::X, "key" = value)]
/// ```
///
/// # Parameter Attributes
///
/// Parameters can be annotated with `#[attr]` to include them as span attributes:
///
/// - `#[attr]` - Uses parameter name as attribute key
/// - `#[attr("custom.key")]` - Uses custom key for the attribute
///
/// # Examples
///
/// ```ignore
/// use apollo_opentelemetry::traced;
/// use opentelemetry::trace::SpanKind;
///
/// // Basic usage - span name defaults to function name
/// #[traced]
/// fn process_data() { }
///
/// // Custom span name
/// #[traced("custom-span")]
/// fn handler() { }
///
/// // With span kind
/// #[traced("handle-request", kind: SpanKind::Server)]
/// async fn handle_request() { }
///
/// // With manual attributes
/// #[traced("db-query", "db.system" = "postgresql")]
/// fn query_database() { }
///
/// // With explicit tracer name
/// #[traced("my-component", "process")]
/// fn process_data() { }
///
/// // With parameter attributes
/// #[traced]
/// fn process(#[attr] user_id: u64, #[attr("request.method")] method: String) { }
///
/// // Full example combining everything
/// #[traced("http-client", "http.request", kind: SpanKind::Client, "http.method" = "GET")]
/// async fn make_request(#[attr("http.status")] status: i64) -> Response { }
/// ```
#[proc_macro_attribute]
pub fn traced(attr: TokenStream, item: TokenStream) -> TokenStream {
    traced::expand(attr.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
