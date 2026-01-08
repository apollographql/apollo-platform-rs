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
/// # Arguments
///
/// - `name = "..."` - Custom span name (defaults to function name)
/// - `kind = SpanKind::X` - Span kind (e.g., `Server`, `Client`, `Internal`)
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
/// // Basic usage - span name defaults to "process_data"
/// #[traced]
/// fn process_data() { }
///
/// // Async function support
/// #[traced]
/// async fn fetch_user(id: u64) -> User { }
///
/// // Custom span name
/// #[traced(name = "custom-span")]
/// fn handler() { }
///
/// // With span kind
/// #[traced(kind = SpanKind::Server)]
/// async fn handle_request() { }
///
/// // With parameter attributes
/// #[traced]
/// fn process(#[attr] user_id: u64, #[attr("request.method")] method: &str) { }
///
/// // Full example
/// #[traced(name = "http.request", kind = SpanKind::Client)]
/// async fn make_request(#[attr("http.url")] url: &str) -> Response { }
/// ```
#[proc_macro_attribute]
pub fn traced(attr: TokenStream, item: TokenStream) -> TokenStream {
    traced::expand(attr.into(), item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}
