# Macro Usage Reference

Complete reference for using the `#[derive(apollo_errors::Error)]` macro.

## Basic Usage

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum QueryValidationError {
    #[error("Unknown field '{field}' on type '{type_name}'")]
    #[diagnostic(
        code(APOLLO_PRODUCT_QUERY_UNKNOWN_FIELD),
        help("Check the schema for available fields")
    )]
    UnknownField {
        /// Field name that was not found
        #[extension]
        field: String,

        /// Type where the field was expected
        #[extension]
        type_name: String,

        /// Line number in the query
        #[extension]
        line: u32,

        /// Column number in the query
        #[extension]
        column: u32,
    },
}
```

The `apollo_errors::Error` derive macro generates implementations for `std::fmt::Display`, `std::error::Error`, and `apollo_errors::Error`. Users must also derive `miette::Diagnostic` to provide error codes and help text.

**Required derives:**
- `Debug` - Standard debug output
- `miette::Diagnostic` - Provides diagnostic codes and help text
- `apollo_errors::Error` - Generates Display, Error, format rendering, and registration

## Extension Fields

Fields marked with `#[extension]` appear in all error output formats.

**Basic field:**
```rust
/// Port number
#[extension]
port: u16,
```

**Field name override:**
```rust
/// Custom field
#[extension("custom_name")]
field_name: String,  // Output as "customName" (snake_case -> camelCase)
```

**Source errors (excluded from output):**
```rust
#[source]
cause: std::io::Error,  // Available in error chain, not in extensions
```

**Field naming:**
- Automatic: `config_file` -> `configFile` (snake_case -> camelCase)
- Override: `#[extension("custom_name")]` -> `customName` (must be snake_case)
- Documentation: Use Rust doc comments (`///`) above extension fields

## Error Codes

Use SCREAMING_SNAKE_CASE for error codes:

```rust
#[diagnostic(code(APOLLO_PRODUCT_CONFIG_INVALID_PORT))]
#[diagnostic(code(APOLLO_PRODUCT_EXECUTION_TIMEOUT))]
#[diagnostic(code(APOLLO_PRODUCT_FETCH_FAILED))]
```

Codes are used directly in output.

## Help Text

```rust
#[diagnostic(
    code(APOLLO_PRODUCT_PARSE_FAILED),
    help("Check for syntax errors around line {line}")
)]
```

Help text appears in error introspection and generated documentation.

## HTTP Status Codes

Override default status code mapping at the variant level:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum ApiError {
    #[error("Rate limit exceeded")]
    #[diagnostic(code(APOLLO_PRODUCT_RATE_LIMIT_EXCEEDED))]
    #[http_status(429)]  // Too Many Requests
    RateLimitExceeded {
        /// Retry after seconds
        #[extension]
        retry_after: u32,
    },

    #[error("Resource not found")]
    #[diagnostic(code(APOLLO_PRODUCT_API_NOT_FOUND))]
    #[http_status(404)]  // Not Found
    NotFound {
        /// Resource identifier
        #[extension]
        resource_id: String,
    },
}
```

**Default mappings:**
- VALIDATION, PARSE -> 400 Bad Request
- AUTH -> 401 Unauthorized
- FORBIDDEN -> 403 Forbidden
- TIMEOUT -> 408 Request Timeout
- RATE_LIMIT -> 429 Too Many Requests
- INTERNAL, EXECUTION -> 500 Internal Server Error
- NETWORK -> 502 Bad Gateway

## From Attribute

Use `#[from]` to automatically generate `From<T>` implementations for error conversion:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum ServiceError {
    #[error("IO operation failed")]
    #[diagnostic(code(SERVICE_IO_FAILED))]
    Io {
        #[from]
        source: std::io::Error,
    },

    #[error("Parse error")]
    #[diagnostic(code(SERVICE_PARSE_FAILED))]
    Parse {
        #[from]
        source: serde_json::Error,
    },
}

// Now you can use the ? operator
fn read_config() -> Result<Config, ServiceError> {
    let content = std::fs::read_to_string("config.json")?;  // IoError -> ServiceError::Io
    let config: Config = serde_json::from_str(&content)?;   // JsonError -> ServiceError::Parse
    Ok(config)
}
```

**`#[from]` behavior:**
- Generates `impl From<FieldType> for ErrorType`
- Implies `#[source]` - the field becomes the error source for `Error::source()`
- Works on both enum variants and struct errors

**Struct example:**
```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
#[error("Configuration failed")]
#[diagnostic(code(CONFIG_FAILED))]
pub struct ConfigError {
    #[from]
    source: std::io::Error,
}

// ConfigError can be created from std::io::Error
let error: ConfigError = io_error.into();
```

## Transparent Variants

Use `#[error(transparent)]` to forward all error behavior to an inner error type:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum InnerError {
    #[error("Database connection failed")]
    #[diagnostic(code(DB_CONNECTION_FAILED), help("Check your database credentials"))]
    #[http_status(503)]
    DatabaseError,

    #[error("Network timeout after {timeout_ms}ms")]
    #[diagnostic(code(NETWORK_TIMEOUT))]
    #[http_status(504)]
    NetworkTimeout {
        #[extension]
        timeout_ms: u64,
    },
}

#[derive(Debug, Error, Diagnostic)]
pub enum ServiceError {
    #[error("Service configuration invalid")]
    #[diagnostic(code(SERVICE_CONFIG_INVALID))]
    ConfigInvalid,

    // Transparent variant forwards all behavior to InnerError
    #[error(transparent)]
    #[diagnostic(transparent)]
    Inner(InnerError),
}
```

**Transparent variant behavior:**
- `Display` - Delegates to inner error's message
- `Error::source()` - Returns inner error as the source
- `to_json()` / `to_graphql()` - Uses inner error's code, message, and fields
- `http_status()` - Returns inner error's HTTP status
- `Diagnostic` - Forwards code, help, and other diagnostic attributes

**Error catalog expansion:**
When using `error_catalog()`, transparent variants are expanded to show the inner type's variants directly. This means the catalog shows all possible error codes without intermediate wrapper types.

## Struct Errors

For single-variant errors, you can use a struct instead of an enum:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
#[error("Configuration error: invalid port {port}")]
#[diagnostic(code(CONFIG_INVALID_PORT), help("Port must be between 1 and 65535"))]
#[http_status(400)]
pub struct ConfigError {
    #[extension]
    pub port: u16,

    #[extension]
    pub config_path: String,
}
```

**Struct error attributes:**
- `#[error("...")]` - Error message (required, at struct level)
- `#[diagnostic(code(...))]` - Error code (required, at struct level)
- `#[diagnostic(help(...))]` - Help text (optional)
- `#[http_status(...)]` - HTTP status code (optional, defaults to 500)
- `#[extension]` - Mark fields as extension fields

Struct errors support all the same features as enum variants, including field interpolation and transparent wrapping:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum WrapperError {
    #[error("Direct error")]
    #[diagnostic(code(WRAPPER_DIRECT))]
    Direct,

    // Transparent variant can wrap a struct error
    #[error(transparent)]
    #[diagnostic(transparent)]
    Config(ConfigError),
}
```

## Supported Field Types

- Primitives: `String`, `u32`, `i64`, `bool`, etc.
- `Option<T>` - Optional fields
- `Vec<T>` - Lists
- Custom types implementing `serde::Serialize`

## Related Documentation

- **[Macro Implementation](./macro.md)** - How the macro works internally
- **[Output Formats](./formats.md)** - Output format specifications
- **[Introduction](./index.md)** - Main library documentation
