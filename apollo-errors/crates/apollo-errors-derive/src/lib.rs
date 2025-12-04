//! Derive macro for apollo-errors
//!
//! This crate provides the `#[derive(Error)]` macro for generating error implementations
//! with support for multiple output formats (GraphQL, JSON, plain text, HTML).
//!
//! **Note:** Users must also derive `miette::Diagnostic` to provide error codes and help text.
//! The `#[diagnostic(...)]` attributes are processed by miette's derive macro.
//!
//! # Architecture
//!
//! The derive macro follows a three-stage pipeline:
//!
//! 1. **Parsing (`parse/`)** - Converts syn AST to typed attribute structures
//!    - Extracts and validates all `#[error]`, `#[diagnostic]`, `#[extension]` attributes
//!
//! 2. **Intermediate Representation (`ir/`)** - Transforms parsed data into code-gen ready form
//!    - `Definition` - Top-level error definition (enum or struct)
//!    - `EnumDefinition` - Enum error type with generics and variants
//!    - `StructDefinition` - Struct error type (single-variant)
//!    - `VariantDefinition` - Each enum variant with message, code, and fields
//!    - `FieldDefinition` - Field info including output name
//!    - `DiagnosticCode` - Structured error code with path components and prefixes
//!
//! 3. **Code Generation (`codegen/`)** - Produces TokenStream implementations
//!    - `enum_codegen/` - Generates implementations for enum errors
//!    - `struct_codegen.rs` - Generates implementations for struct errors
//!
//! # Example
//!
//! ```ignore
//! use apollo_errors::Error;
//! use miette::Diagnostic;
//!
//! #[derive(Debug, Error, Diagnostic)]
//! enum MyError {
//!     #[error("Invalid configuration")]
//!     #[diagnostic(code(MY_APP_CONFIG_INVALID))]
//!     InvalidConfig {
//!         #[extension]
//!         api_key: String,
//!     },
//! }
//! ```

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod codegen;
mod ir;
mod parse;

/// Derive macro for apollo-errors Error trait
///
/// **Important:** You must also derive `miette::Diagnostic` separately to provide
/// error codes and help text. This macro reads the diagnostic code from miette at runtime.
///
/// Generates implementations for:
/// - `std::fmt::Display` - With field interpolation
/// - `std::error::Error` - With source chaining support
/// - `apollo_errors::Error` - Multi-format rendering (JSON, GraphQL, HTML, text)
///
/// # Attributes
///
/// ## Variant-level attributes:
/// - `#[error("message")]` - Error message for Display. Supports `{field_name}` interpolation.
/// - `#[diagnostic(...)]` - Parsed by miette: code, help, url, severity
/// - `#[http_status(code)]` - HTTP status code (e.g., 404, 500). Defaults to 500
///
/// ## Field-level attributes:
/// - `#[extension]` - Include this field in error extensions (GraphQL/JSON output)
/// - `#[source]` - Mark field as the error source (implements std::error::Error::source())
/// - `#[from]` - Generate `From<FieldType>` impl for this error (implies `#[source]`)
#[proc_macro_derive(
    Error,
    attributes(error, diagnostic, extension, http_status, source, from)
)]
pub fn derive_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    match parse::parse_error_derive(input) {
        Ok(ir) => {
            let tokens = codegen::generate(&ir);
            TokenStream::from(tokens)
        }
        Err(err) => err.to_compile_error().into(),
    }
}
