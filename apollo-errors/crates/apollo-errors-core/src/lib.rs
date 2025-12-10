//! Core types and traits for the `apollo-errors` crate.
//!
//! This crate should not be used directly. Use `apollo_errors` instead,
//! which re-exports everything you need.

mod catalog;
mod error;
mod ext;
pub(crate) mod html;
mod metadata;
mod registry;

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

#[doc(hidden)]
pub mod private {
    pub use crate::html::HtmlEscaped;
    pub use crate::registry::ERROR_REGISTRY;
    pub use linkme;
    pub use serde_json;
}
