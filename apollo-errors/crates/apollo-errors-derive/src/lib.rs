//! Derive macro for apollo-errors
//!
//! This crate provides the `#[derive(Error)]` macro for generating error implementations
//! with support for multiple output formats (GraphQL, JSON, plain text, HTML) and
//! built-in redaction for sensitive data.
//!
//! # Architecture
//!
//! The derive macro follows a three-stage pipeline:
//!
//! 1. **Parsing (`parse/`)** - Converts syn AST to typed attribute structures
//!    - Extracts and validates all `#[error]`, `#[diagnostic]`, `#[extension]` attributes
//!    - Handles field-level attributes like `#[redact]`, `#[label]`, `#[related]`
//!
//! 2. **Intermediate Representation (`ir/`)** - Transforms parsed data into code-gen ready form
//!    - `Definition` - Top-level error definition (enum or struct)
//!    - `EnumDefinition` - Enum error type with generics and variants
//!    - `StructDefinition` - Struct error type (single-variant)
//!    - `VariantDefinition` - Each enum variant with message, code, and fields
//!    - `FieldDefinition` - Field info including redaction strategy and output name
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
//! #[derive(Error, Diagnostic)]
//! #[error_props(code_prefix = "MY_APP")]
//! enum MyError {
//!     #[error("Invalid configuration")]
//!     #[code(config::invalid)]
//!     InvalidConfig {
//!         #[extension]
//!         #[redact(fixed = 4)]
//!         api_key: String,
//!     },
//! }
//! ```

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod codegen;
mod ir;
mod parse;

/// Derive macro for apollo-errors Error trait
///
/// Generates implementations for:
/// - `std::fmt::Display` - With field interpolation and automatic redaction
/// - `std::error::Error` - With source chaining support
/// - `miette::Diagnostic` - With codes, help text, labels, and source spans
/// - `apollo_errors::Error` - Multi-format rendering (JSON, GraphQL, HTML, text)
///
/// # Attributes
///
/// ## Enum-level attributes:
/// - `#[error_props(code_prefix = "PREFIX")]` - Prefix for all error codes
///
/// ## Variant-level attributes:
/// - `#[error("message")]` - Error message for Display. Supports `{field_name}` interpolation with automatic redaction.
/// - `#[diagnostic(code(path::to::code))]` - Diagnostic code (e.g., `config::invalid_port`)
/// - `#[diagnostic(help("help text"))]` - Optional help text for diagnostics
/// - `#[diagnostic(url("https://..."))]` - Optional URL linking to documentation
/// - `#[diagnostic(severity(Warning))]` - Optional severity level (Warning, Error, Advice)
/// - `#[http_status(code)]` - HTTP status code (e.g., 404, 500). Defaults to 500
///
/// ## Field-level attributes:
/// - `#[extension]` - Include this field in error extensions (GraphQL/JSON output)
/// - `#[source]` - Mark field as the error source (implements both std::error::Error::source() and miette::Diagnostic::diagnostic_source())
/// - `#[related]` - Mark field as containing related diagnostics (for miette)
/// - `#[source_code]` - Mark field as containing source code (for miette)
/// - `#[label("text")]` - Mark field as a labeled span (for miette)
/// - `#[redact(skip)]` - Never redact this field
/// - `#[redact(password)]` - Redact as password (********)
/// - `#[redact(card)]` - Redact as credit card (preserve first 4 and last 4)
/// - `#[redact(email)]` - Email redaction (shows first/last char of local part)
/// - `#[redact(ip)]` - IP address redaction (shows first two octets/groups)
/// - `#[redact(url)]` - URL redaction (shows path only)
/// - `#[redact(last4)]` - Show last 4 characters only
/// - `#[redact(first4)]` - Show first 4 characters only
/// - `#[redact(fixed = N)]` - Show first N characters, redact rest
/// - `#[redact(all)]` - Fully redact this field
/// - `#[from]` - Generate `From<FieldType>` impl for this error (implies `#[source]`)
#[proc_macro_derive(
    Error,
    attributes(
        error_props,
        error,
        diagnostic,
        extension,
        redact,
        http_status,
        source,
        from,
        related,
        source_code,
        label
    )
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
