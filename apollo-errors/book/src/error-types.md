# Macro Usage Reference

Complete reference for using the `#[derive(apollo_errors::Error)]` macro.

## Basic Usage

```rust
use apollo_errors::Error;

#[derive(Debug, Error)]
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

The `apollo_errors::Error` derive macro generates implementations for `std::fmt::Display`, `std::error::Error`, `miette::Diagnostic`, and `apollo_errors::Error`.

**Required derives:**
- `Debug` - Standard debug output
- `apollo_errors::Error` - Generates all trait implementations and registration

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
#[derive(Debug, Error)]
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
