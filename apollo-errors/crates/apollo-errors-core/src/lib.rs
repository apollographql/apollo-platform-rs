//! Core types and traits for apollo-errors
//!
//! This crate provides the fundamental building blocks for the apollo-errors error handling system.
//!
//! # Architecture
//!
//! ## Core Error Trait
//!
//! The [`Error`] trait extends `std::error::Error` and `miette::Diagnostic` with
//! multi-format rendering capabilities (JSON, GraphQL, HTML, text).
//!
//! ## Type Registry
//!
//! The error registry enables dynamic dispatch to concrete error types without trait objects.
//! Built at compile time using [linkme](https://github.com/dtolnay/linkme).
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/type_registry.mmd"))]
//!
//! ## Dynamic Error Handling
//!
//! The [`ErrorExt`] trait provides a blanket implementation for all `std::error::Error` types,
//! enabling format conversion even for unknown error types.
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/dynamic_error_handling.mmd"))]
//!
//! ## Error Metadata
//!
//! Types like [`ErrorMetadata`], [`FieldMetadata`], and [`VariantMetadata`] provide
//! compile-time metadata about error types, variants, and fields. Used by the registry
//! and for runtime introspection.
//!
//! # Wrapper Type Support
//!
//! The registry automatically handles common wrapper types, making it seamless to work
//! with errors in different contexts:
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/wrapper_types.mmd"))]
//!
//! # Example
//!
//! ```rust,ignore
//! use apollo_errors_core::{Error, ErrorExt, get_all_errors};
//!
//! // Direct error
//! let error1 = MyError::Variant;
//! let json1 = error1.to_json();
//!
//! // Boxed error - works the same
//! let error2: Box<dyn std::error::Error> = Box::new(MyError::Variant);
//! let json2 = error2.to_json();
//!
//! // Query all registered errors
//! for entry in get_all_errors() {
//!     println!("Registered: {}", entry.type_name);
//! }
//! ```

// Internal modules - users should use the re-exports below
mod catalog;
mod error;
mod ext;
mod metadata;

// Registry module must be public for the derive macro to access ERROR_REGISTRY
mod registry;

// === Public API ===

// Core trait that all apollo errors implement
pub use error::{Error, diagnostic_code, diagnostic_help};

// Extension traits for dynamic error formatting
pub use ext::{ErrorExt, HeapErrorExt};

// Metadata types for error introspection
pub use metadata::{
    ErrorMetadata, FieldMetadata, RegularVariantMetadata, TransparentVariantMetadata,
    VariantMetadata,
};

// Registry for error introspection (catalog, documentation generation)
pub use registry::{ErrorRegistryEntry, error_metadata};

// Catalog with expanded transparent variants
pub use catalog::{CatalogErrorEntry, CatalogVariantEntry, error_catalog};

// === Hidden (internal use only) ===
#[doc(hidden)]
pub mod private {
    pub use crate::registry::ERROR_REGISTRY;
    pub use linkme;
}
