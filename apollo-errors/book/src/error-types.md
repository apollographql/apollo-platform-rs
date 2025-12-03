# Macro Usage Reference

Complete reference for using the `#[derive(apollo_errors::Error)]` macro.

## Basic Usage

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum QueryValidationError {
    #[error("Unknown field '{field}' on type '{type_name}'")]
    #[diagnostic(
        code(apollo_product::query::unknown_field),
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

**Required derives:**
- `Debug` - Standard debug output
- `miette::Diagnostic` - Provides error codes, help text, and diagnostic features
- `apollo_errors::Error` - Generates Display, std::error::Error, multi-format rendering, and registry registration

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

**Redacted field:**
```rust
/// API key
#[extension]
#[redact(all)]
api_key: String,  // Fully redacted

#[extension]
#[redact(password)]
password: String,  // Output as "********"
```

**Partial redaction:**
```rust
/// Connection string
#[extension]
#[redact(url)]
connection_string: String,  // Shows path only

#[extension]
#[redact(last4)]
credit_card: String,  // Shows last 4 chars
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

Use hierarchical error codes: `{product}::{component}::{specific_error}`

```rust
#[diagnostic(code(apollo_product::config::invalid_port))]
#[diagnostic(code(apollo_product::execution::timeout))]
#[diagnostic(code(apollo_product::fetch::failed))]
```

Codes are automatically converted for output:
```
apollo_product::config::invalid_port -> APOLLO_PRODUCT_CONFIG_INVALID_PORT
```

## Help Text

```rust
#[diagnostic(
    code(apollo_product::parse::failed),
    help("Check for syntax errors around line {line}")
)]
```

Help text appears in error introspection and generated documentation.

## HTTP Status Codes

Override default status code mapping at the variant level:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum ApiError {
    #[error("Rate limit exceeded")]
    #[diagnostic(code(apollo_product::rate_limit::exceeded))]
    #[http_status(429)]  // Too Many Requests
    RateLimitExceeded {
        /// Retry after seconds
        #[extension]
        retry_after: u32,
    },

    #[error("Resource not found")]
    #[diagnostic(code(apollo_product::api::not_found))]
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

#[derive(Debug, Diagnostic, Error)]
pub enum ServiceError {
    #[error("IO operation failed")]
    #[diagnostic(code(service::io_failed))]
    Io {
        #[from]
        source: std::io::Error,
    },

    #[error("Parse error")]
    #[diagnostic(code(service::parse_failed))]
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

#[derive(Debug, Diagnostic, Error)]
#[error("Configuration failed")]
#[diagnostic(code(config::failed))]
pub struct ConfigError {
    #[from]
    source: std::io::Error,
}

// ConfigError can be created from std::io::Error
let error: ConfigError = io_error.into();
```

## Transparent Variants

Use `#[diagnostic(transparent)]` to forward all error behavior to an inner error type:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum InnerError {
    #[error("Database connection failed")]
    #[diagnostic(code(db::connection_failed), help("Check your database credentials"))]
    #[http_status(503)]
    DatabaseError,

    #[error("Network timeout after {timeout_ms}ms")]
    #[diagnostic(code(network::timeout))]
    #[http_status(504)]
    NetworkTimeout {
        #[extension]
        timeout_ms: u64,
    },
}

#[derive(Debug, Diagnostic, Error)]
pub enum ServiceError {
    #[error("Service configuration invalid")]
    #[diagnostic(code(service::config_invalid))]
    ConfigInvalid,

    // Transparent variant forwards all behavior to InnerError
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

**Important:** Transparent variants must have exactly one unnamed field containing the inner error type. Do not add `#[error("...")]` to transparent variants - the inner type's Display is used automatically.

**Error catalog expansion:**
When using `error_catalog()`, transparent variants are expanded to show the inner type's variants directly. This means the catalog shows all possible error codes without intermediate wrapper types.

## Struct Errors

For single-variant errors, you can use a struct instead of an enum:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
#[error("Configuration error: invalid port {port}")]
#[diagnostic(code(config::invalid_port), help("Port must be between 1 and 65535"))]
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
- `#[redact(...)]` - Redaction strategies on fields

Struct errors support all the same features as enum variants, including field interpolation, redaction, and transparent wrapping:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum WrapperError {
    #[error("Direct error")]
    #[diagnostic(code(wrapper::direct))]
    Direct,

    // Transparent variant can wrap a struct error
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
- **[Redaction](./redaction.md)** - Redaction strategies
- **[Introduction](./index.md)** - Main library documentation
