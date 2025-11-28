//! Error registry for dynamic dispatch
//!
//! This module provides a compile-time error registry that enables dynamic dispatch
//! to concrete error types without requiring trait objects or virtual dispatch.
//!
//! # How It Works
//!
//! The registry uses [linkme](https://github.com/dtolnay/linkme) to collect error
//! type information at compile time. Each error type that derives `apollo_errors::Error`
//! registers itself with render functions for all supported formats.
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/registry_dispatch.mmd"))]
//!
//! # Wrapper Type Support
//!
//! The registry automatically handles errors wrapped in common smart pointer types:
//!
//! - Direct: `MyError`
//! - Boxed: `Box<MyError>`
//! - Reference counted: `Arc<MyError>`
//! - Nested: `Box<Arc<MyError>>`
//!
//! This is achieved by trying multiple downcast strategies in each render function:
//!
//! ```rust,ignore
//! // Generated render function tries all wrapper types
//! fn render_json(any: &dyn Any) -> Option<Value> {
//!     // Try direct downcast
//!     if let Some(err) = any.downcast_ref::<MyError>() {
//!         return Some(err.to_json());
//!     }
//!
//!     // Try Box<T>
//!     if let Some(boxed) = any.downcast_ref::<Box<MyError>>() {
//!         return Some(boxed.as_ref().to_json());
//!     }
//!
//!     // Try Arc<T>
//!     if let Some(arc) = any.downcast_ref::<Arc<MyError>>() {
//!         return Some(arc.as_ref().to_json());
//!     }
//!
//!     // Try Box<Arc<T>>
//!     if let Some(box_arc) = any.downcast_ref::<Box<Arc<MyError>>>() {
//!         return Some(box_arc.as_ref().as_ref().to_json());
//!     }
//!
//!     None
//! }
//! ```
//!
//! # Example
//!
//! ```rust,ignore
//! use apollo_errors_core::{get_all_errors, ErrorExt};
//!
//! // All of these work automatically
//! let e1 = MyError::Variant;
//! let e2 = Box::new(MyError::Variant);
//! let e3 = Arc::new(MyError::Variant);
//!
//! let json1 = e1.to_json();
//! let json2 = e2.to_json();
//! let json3 = e3.to_json();
//!
//! // Query all registered errors
//! for entry in get_all_errors() {
//!     println!("Type: {}", entry.type_name);
//!     println!("Metadata: {:?}", entry.metadata);
//! }
//! ```

use crate::metadata::ErrorMetadata;
use std::any::TypeId;
use std::error::Error as StdError;

/// Function pointer type for rendering an error to JSON
///
/// Takes a `&(dyn Error + 'static)` and uses `downcast_ref` to get the concrete type.
/// Returns None if the error is not of the expected type.
/// Returns Some(Err) if serialization fails.
pub type JsonRenderFn =
    fn(&(dyn StdError + 'static)) -> Option<Result<serde_json::Value, serde_json::Error>>;

/// Function pointer type for rendering an error to debug format
pub type DebugRenderFn = fn(&(dyn StdError + 'static)) -> Option<String>;

/// Function pointer type for rendering an error to HTML
pub type HtmlRenderFn = fn(&(dyn StdError + 'static)) -> Option<String>;

/// Function pointer type for rendering an error to GraphQL format
/// Returns None if the error is not of the expected type.
/// Returns Some(Err) if serialization fails.
pub type GraphqlRenderFn =
    fn(&(dyn StdError + 'static)) -> Option<Result<serde_json::Value, serde_json::Error>>;

/// Function pointer type for rendering an error to plain text
pub type TextRenderFn = fn(&(dyn StdError + 'static)) -> Option<String>;

/// Function pointer type for getting the HTTP status code from an error
pub type HttpStatusFn = fn(&(dyn StdError + 'static)) -> Option<u16>;

/// Registry entry for each error type
pub struct ErrorRegistryEntry {
    /// TypeId of the error type for fast matching
    pub type_id: TypeId,

    /// Human-readable type name for debugging
    pub type_name: &'static str,

    /// Metadata about the error type (codes, messages, fields, etc.)
    pub metadata: &'static ErrorMetadata,

    /// Render to JSON format (serde_json::Value)
    pub render_json: JsonRenderFn,

    /// Render to debug format (String)
    pub render_debug: DebugRenderFn,

    /// Render to HTML format (String)
    pub render_html: HtmlRenderFn,

    /// Render to GraphQL format (serde_json::Value)
    pub render_graphql: GraphqlRenderFn,

    /// Render to plain text format (String)
    pub render_text: TextRenderFn,

    /// Get HTTP status code from error instance
    pub http_status: HttpStatusFn,
}

/// Distributed slice holding all registered errors
///
/// Each error type adds an entry to this slice at compile time via linkme.
///
/// Note: This is an internal implementation detail. Users should use [`error_metadata2()`]
/// instead, which provides the same data in a more stable API.
#[doc(hidden)]
#[linkme::distributed_slice]
pub static ERROR_REGISTRY: [ErrorRegistryEntry] = [..];

/// Generic helper to render an error using a specific render function
fn render_with<T, F>(error: &(dyn StdError + 'static), get_render_fn: F) -> Option<T>
where
    F: Fn(&ErrorRegistryEntry) -> fn(&(dyn StdError + 'static)) -> Option<T>,
{
    for entry in ERROR_REGISTRY {
        let render_fn = get_render_fn(entry);

        if let Some(rendered) = render_fn(error) {
            return Some(rendered);
        }
    }
    None
}

/// Render an error to JSON format
pub(crate) fn render_json(
    error: &(dyn StdError + 'static),
) -> Option<Result<serde_json::Value, serde_json::Error>> {
    render_with(error, |entry| entry.render_json)
}

/// Render an error to debug format
pub(crate) fn render_debug(error: &(dyn StdError + 'static)) -> Option<String> {
    render_with(error, |entry| entry.render_debug)
}

/// Render an error to HTML format
pub(crate) fn render_html(error: &(dyn StdError + 'static)) -> Option<String> {
    render_with(error, |entry| entry.render_html)
}

/// Render an error to GraphQL format
pub(crate) fn render_graphql(
    error: &(dyn StdError + 'static),
) -> Option<Result<serde_json::Value, serde_json::Error>> {
    render_with(error, |entry| entry.render_graphql)
}

/// Render an error to plain text format
pub(crate) fn render_text(error: &(dyn StdError + 'static)) -> Option<String> {
    render_with(error, |entry| entry.render_text)
}

/// Get HTTP status code from an error instance
pub(crate) fn http_status(error: &(dyn StdError + 'static)) -> Option<u16> {
    render_with(error, |entry| entry.http_status)
}

/// Get all registered error registry entries
///
/// Returns a slice of all error types registered in the binary.
/// This is useful for generating error catalogs, documentation, or API specifications.
///
/// # Example
///
/// ```ignore
/// use apollo_errors_core::get_all_errors;
///
/// for entry in get_all_errors() {
///     println!("Type: {}", entry.type_name);
///     println!("Metadata: {:?}", entry.metadata);
/// }
/// ```
pub fn error_metadata2() -> &'static [ErrorRegistryEntry] {
    &ERROR_REGISTRY
}
