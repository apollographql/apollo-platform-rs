//! Core Error trait definition

/// The core trait for apollo errors.
///
/// This trait extends `std::error::Error`, `thiserror::Error`, and `miette::Diagnostic`
/// to provide multi-format rendering with automatic redaction.
///
/// # Derive Macro
///
/// Use `#[derive(apollo_errors::Error)]` to automatically implement this trait.
/// The derive macro generates format renderers that integrate with veil for redaction.
///
/// # Example
///
/// ```ignore
/// use apollo_errors::Error;
/// use veil::Redact;
///
/// #[derive(Debug, Error, Redact)]
/// #[redact(all)]
/// pub enum MyError {
///     #[error("Something went wrong")]
///     #[diagnostic(code(my_product::component::error_name))]
///     SomethingWrong {
///         #[extension]
///         field: String,
///     },
/// }
/// ```
pub trait Error: std::error::Error + miette::Diagnostic {
    /// Render this error as JSON format
    ///
    /// Returns a serde_json::Value with:
    /// - `error`: The error code
    /// - `message`: The error message
    /// - Additional fields from `#[extension]` fields
    ///
    /// # Errors
    ///
    /// Returns an error if any field fails to serialize to JSON
    fn to_json(&self) -> Result<serde_json::Value, serde_json::Error>;

    /// Render this error in debug format
    ///
    /// Returns a detailed debug representation
    fn to_debug(&self) -> String;

    /// Render this error as HTML
    ///
    /// Returns an HTML representation suitable for browser display
    fn to_html(&self) -> String;

    /// Render this error as GraphQL JSON format
    ///
    /// Returns a serde_json::Value with:
    /// - `message`: The error message
    /// - `extensions`: Additional structured data from `#[extension]` fields
    /// - `code`: The diagnostic code (e.g., APOLLO_PRODUCT_COMPONENT_ERROR)
    ///
    /// # Errors
    ///
    /// Returns an error if any field fails to serialize to JSON
    fn to_graphql(&self) -> Result<serde_json::Value, serde_json::Error>;

    /// Render this error as plain text
    ///
    /// Returns a human-readable plain text representation
    fn to_text(&self) -> String;

    /// Get the HTTP status code for this error
    ///
    /// Returns the appropriate HTTP status code (e.g., 400, 404, 500).
    /// Defaults to 500 if not specified.
    fn http_status(&self) -> u16;
}
