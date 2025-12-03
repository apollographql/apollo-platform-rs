//! Structured error handling with automatic format conversion and redaction.
//!
//! This crate provides a comprehensive error handling solution that combines structured
//! error types with automatic multi-format rendering, field-level redaction, and dynamic
//! dispatch capabilities.
//!
//! # Quick Start
//!
//! ```rust
//! use apollo_errors::Error;
//! use miette::Diagnostic;
//!
//! #[derive(Debug, Error, Diagnostic)]
//! pub enum AuthError {
//!     #[error("Invalid credentials for user {username} with password {password}")]
//!     #[diagnostic(code(auth::invalid_credentials), help("Check your username and password"))]
//!     InvalidCredentials {
//!         #[extension]
//!         username: String,
//!
//!         #[extension]
//!         #[redact(password)]
//!         password: String,
//!     },
//! }
//!
//! // Use with automatic format conversion
//! let error = AuthError::InvalidCredentials {
//!     username: "alice".to_string(),
//!     password: "secret".to_string(),
//! };
//!
//! // Display output with automatic redaction
//! let display = format!("{}", error);
//! assert!(display.contains("alice"));
//! assert!(display.contains("********")); // Password redacted
//!
//! // Multi-format rendering
//! let graphql = error.to_graphql().unwrap(); // Password automatically redacted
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
//! Each error can be rendered to multiple formats with automatic field extraction
//! and redaction:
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
//! - `#[redact(strategy)]` - Redaction strategy for this field
//!
//! # Redaction Strategies
//!
//! | Strategy | Example | Output | Use Case |
//! |----------|---------|--------|----------|
//! | `none` | `"value"` | `"value"` | Public fields |
//! | `full` | `"secret"` | `"[REDACTED]"` | Complete hiding |
//! | `password` | `"pass123"` | `"********"` | Passwords |
//! | `email` | `"alice@example.com"` | `"a***e@example.com"` | Email addresses |
//! | `ip` | `"192.168.1.100"` | `"192.168.*.*"` | IP addresses |
//! | `url` | `"https://example.com/api/key"` | `"****/api/key"` | URLs |
//! | `last4` | `"4111111111111111"` | `"************1111"` | Cards |
//! | `first4` | `"4111111111111111"` | `"4111************"` | Accounts |
//! | `card` | `"4111-1111-1111-1111"` | `"4111-****-****-1111"` | Formatted cards |
//! | `fixed(n)` | `"secret"` | `"••••••"` (n chars) | Custom masking |
//!
//! # Important: Required Derives
//!
//! You must derive both traits:
//! - `miette::Diagnostic` - For diagnostic codes and rich error reporting
//! - `apollo_errors::Error` - For multi-format rendering and redaction
//!
//! The `apollo_errors::Error` derive macro automatically generates:
//! - `impl std::fmt::Display` - Error message with field interpolation and automatic redaction
//! - `impl std::error::Error` - Standard error trait with source chaining
//! - `impl apollo_errors::Error` - Multi-format rendering (JSON, GraphQL, HTML, text)
//! - Registry entries for dynamic dispatch
//!
//! The `miette::Diagnostic` derive macro generates:
//! - `impl miette::Diagnostic` - Diagnostic codes, help text, and related errors
//!
//! The `#[error("message")]` attribute supports field interpolation using `{field_name}` syntax.
//! Fields referenced in error messages are automatically redacted according to their `#[redact]`
//! strategy in the Display output.
//!
//! # Examples
//!
//! ## Basic Error with Redaction
//!
//! ```rust
//! use apollo_errors::Error;
//! use miette::Diagnostic;
//!
//! #[derive(Debug, Error, Diagnostic)]
//! pub enum PaymentError {
//!     #[error("Payment failed for card {card_number}")]
//!     #[diagnostic(code(payment::card_declined))]
//!     #[http_status(402)]
//!     CardDeclined {
//!         #[extension]
//!         #[redact(card)]
//!         card_number: String,  // Automatically redacted in Display and extensions
//!
//!         #[extension]
//!         amount: f64,
//!     },
//! }
//!
//! let error = PaymentError::CardDeclined {
//!     card_number: "4111111111111111".to_string(),
//!     amount: 99.99,
//! };
//! let display = format!("{}", error);
//! // Card redaction shows ************ + last 4 digits (hides card length)
//! assert!(display.contains("************1111"));
//! ```
//!
//! ## Error with Source Chaining
//!
//! ```rust
//! use apollo_errors::Error;
//! use miette::Diagnostic;
//!
//! #[derive(Debug, Error, Diagnostic)]
//! pub enum InnerError {
//!     #[error("inner error")]
//!     #[diagnostic(code(app::inner_error))]
//!     Inner,
//! }
//!
//! #[derive(Debug, Error, Diagnostic)]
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
//! use miette::Diagnostic;
//!
//! #[derive(Debug, Error, Diagnostic)]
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
