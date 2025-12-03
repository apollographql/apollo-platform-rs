//! Structured error handling with automatic format conversion.
//!
//! This crate provides a comprehensive error handling solution that combines structured
//! error types with automatic multi-format rendering and dynamic dispatch capabilities.
//!
//! # Quick Start
//!
//! ```rust
//! use apollo_errors::Error;
//!
//! #[derive(Debug, Error)]
//! #[error_props(code_prefix = "MY_APP")]
//! pub enum AuthError {
//!     #[error("Invalid credentials for user {username}")]
//!     #[diagnostic(code(auth::invalid_credentials))]
//!     InvalidCredentials {
//!         #[extension]
//!         username: String,
//!     },
//! }
//!
//! // Use with automatic format conversion
//! let error = AuthError::InvalidCredentials {
//!     username: "alice".to_string(),
//! };
//!
//! // Display output
//! let display = format!("{}", error);
//! assert!(display.contains("alice"));
//!
//! // Multi-format rendering
//! let graphql = error.to_graphql().unwrap();
//! let json = error.to_json().unwrap();
//! let html = error.to_html();
//! let text = error.to_text();
//! ```
//!
//! # Architecture Overview
//!
//! The crate is built around three main concepts:
//!
//! ## 1. Error Registry
//!
//! Uses [linkme](https://github.com/dtolnay/linkme) to build a compile-time registry
//! of error types. This enables dynamic dispatch without trait objects.
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/error_registry.mmd"))]
//!
//! ## 2. Multi-Format Rendering
//!
//! Each error can be rendered to multiple formats with automatic field extraction:
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/multi_format_rendering.mmd"))]
//!
//! ## 3. Dynamic Dispatch
//!
//! The [`ErrorExt`] trait enables formatting any error type, even through trait objects:
//!
#![cfg_attr(all(doc, feature = "simple-mermaid"), doc = simple_mermaid::mermaid!("mermaid/dynamic_dispatch.mmd"))]
//!
//! # Attributes
//!
//! ## Error-level Attributes
//!
//! - `#[error_props(code_prefix = "PREFIX")]` - Prefix for all error codes
//!
//! ## Variant-level Attributes
//!
//! - `#[diagnostic(code(component::error_name))]` - Error code (required)
//! - `#[diagnostic(help("..."))]` - Help text
//! - `#[diagnostic(url("..."))]` - Documentation URL
//! - `#[http_status(400)]` - HTTP status code (default: 500)
//!
//! ## Field-level Attributes
//!
//! - `#[extension]` - Include field in error output
//! - `#[source]` - Mark as error source for chaining
//! - `#[from]` - Generate `From<T>` impl for this field (implies `#[source]`)
//!
//! # Important: Required Derives
//!
//! You must derive `Debug` alongside `apollo_errors::Error`:
//!
//! ```rust,ignore
//! #[derive(Debug, Error)]  // Debug is required
//! pub enum MyError { ... }
//! ```
//!
//! The `apollo_errors::Error` derive macro automatically generates:
//! - `impl std::fmt::Display` - Error message with field interpolation
//! - `impl std::error::Error` - Standard error trait with source chaining
//! - `impl miette::Diagnostic` - Diagnostic codes, help text, labels, and source code spans
//! - `impl apollo_errors::Error` - Multi-format rendering (JSON, GraphQL, HTML, text)
//! - Registry entries for dynamic dispatch
//!
//! The `#[error("message")]` attribute supports field interpolation using `{field_name}` syntax.
//!
//! # Examples
//!
//! ## Error with Source Chaining
//!
//! ```rust
//! use apollo_errors::Error;
//!
//! #[derive(Debug, Error)]
//! pub enum InnerError {
//!     #[error("inner error")]
//!     #[diagnostic(code(app::inner_error))]
//!     Inner,
//! }
//!
//! #[derive(Debug, Error)]
//! pub enum DatabaseError {
//!     #[error("Failed to connect to database")]
//!     #[diagnostic(code(db::connection_failed))]
//!     ConnectionFailed {
//!         #[source]  // Implements both std::error::Error::source() and miette::Diagnostic::diagnostic_source()
//!         cause: InnerError,
//!     },
//! }
//!
//! let inner = InnerError::Inner;
//! let error = DatabaseError::ConnectionFailed { cause: inner };
//! // Error implements std::error::Error
//! let _display = format!("{}", error);
//! ```
//!
//! ## Dynamic Error Handling
//!
//! ```rust
//! use apollo_errors::{Error, ErrorExt, HeapErrorExt};
//!
//! #[derive(Debug, Error)]
//! pub enum TestError {
//!     #[error("test error")]
//!     #[diagnostic(code(test::error))]
//!     Test,
//! }
//!
//! fn handle_any_error(error: Box<dyn std::error::Error + Send + Sync>) {
//!     // Works with any error, even if not apollo_errors::Error
//!     let json = error.to_json().unwrap();
//!     let graphql = error.to_graphql().unwrap();
//!
//!     // Known errors use registered renderers
//!     // Unknown errors get sensible defaults
//! }
//!
//! let error: Box<dyn std::error::Error + Send + Sync> = Box::new(TestError::Test);
//! handle_any_error(error);
//! ```
//!
//! ## HTTP Service Integration
//!
//! ```rust,ignore
//! use apollo_errors::tower_http::ErrorLayer;
//! use tower::ServiceBuilder;
//!
//! let service = ServiceBuilder::new()
//!     .layer(ErrorLayer::new())  // Handles Accept header negotiation
//!     .service_fn(my_handler);
//! ```

// Re-export core types and traits
pub use apollo_errors_core::*;

// Re-export the derive macro
pub use apollo_errors_derive::Error;

// Re-export miette for user convenience
pub use miette;

// Tower HTTP integration
#[cfg(feature = "tower")]
pub mod tower_http;
