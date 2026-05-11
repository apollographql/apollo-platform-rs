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
        code(query::unknown_field),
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

The `apollo_errors::Error` derive macro generates implementations for `std::fmt::Display`, `std::error::Error`, and `apollo_errors::Error`. Users must derive `Debug` and `miette::Diagnostic` to provide error codes and help text.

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

**Optional fields:**
```rust
/// Retry delay in seconds (omitted from output when None)
#[extension]
retry_after: Option<u64>,
```

Fields typed as `Option<T>` are automatically detected. When the value is `None`, the field is omitted entirely from serialization output.

> **Note:** Optional fields cannot be referenced in `#[error("...")]` messages since `Option<T>` doesn't implement `Display`. Use optional fields only for extension data, not for message interpolation.

**Renamed fields:**

Use `rename` to change the output name for a field:

```rust
/// User identifier
#[extension(rename = "userId")]
user_id: String,
```

All case variants are pre-computed from the `rename` value (or the field name when no rename is given) and selected at render time via `FormatConfig::field_case`:

```rust
use apollo_errors::{FormatConfig, FieldCase};

// Default: snake_case output
let config = FormatConfig::default();
error.to_json(&config)?;  // { "user_id": "alice" }

// camelCase output
let config = FormatConfig { field_case: FieldCase::CamelCase, ..Default::default() };
error.to_json(&config)?;  // { "userId": "alice" }
```

Given `#[extension(rename = "userId")]`, the output key for each `FieldCase` variant:

| `FieldCase` variant | Output key |
|---------------------|------------|
| `SnakeCase` (default) | `user_id` |
| `CamelCase` | `userId` |
| `PascalCase` | `UserId` |
| `ScreamingSnakeCase` | `USER_ID` |
| `KebabCase` | `user-id` |

When no `rename` is specified, the same transformation applies to the Rust field name instead. When `rename` is present, it is the input to all case transformations — the Rust field name is never used in error output.

**Source errors (excluded from output):**
```rust
#[source]
cause: std::io::Error,  // Available in error chain, not in extensions
```

**Field naming:**
- Field names default to `snake_case` in output; use `FormatConfig::field_case` to change this
- Documentation: Use Rust doc comments (`///`) above extension fields

## Error Codes

Error codes must have at least two `::` separated segments, all lowercase:

```rust
#[diagnostic(code(config::invalid_port))]
#[diagnostic(code(execution::timeout))]
#[diagnostic(code(network::fetch_failed))]
```

### Naming Conventions

Use descriptive, domain-specific prefixes. Do not include application or product names in error codes.

**Recommended patterns:**

- `<component>::<error>` - Simple errors within a component
- `<component>::<category>::<error>` - More specific errors in a related group

**Good examples:**
```rust
#[diagnostic(code(auth::invalid_token))]
#[diagnostic(code(auth::session_expired))]
#[diagnostic(code(config::parse_failed))]
#[diagnostic(code(query::validation::unknown_field))]
#[diagnostic(code(network::connection_refused))]
```

**Avoid:**
```rust
// Don't include app/product names
#[diagnostic(code(my_app::auth::failed))]      // ✗
#[diagnostic(code(apollo_router::timeout))]    // ✗

// Use lowercase with underscores, not screaming snake case
#[diagnostic(code(AUTH_FAILED))]               // ✗
```

### Code Case Formatting

By default error codes are output as-is. Use `FormatConfig::code_case` to control the format:

```rust
use apollo_errors::{FormatConfig, CodeCase};

let config = FormatConfig { code_case: CodeCase::CamelCase, ..Default::default() };
error.to_json(&config)?;  // { "error": "authInvalidToken", ... }
```

Given `#[diagnostic(code(auth::invalid_token))]`, the output code for each `CodeCase` variant:

| `CodeCase` variant | Output code |
|--------------------|-------------|
| `Default` (default) | `auth::invalid_token` |
| `ScreamingSnakeCase` | `AUTH_INVALID_TOKEN` |
| `CamelCase` | `authInvalidToken` |
| `PascalCase` | `AuthInvalidToken` |
| `KebabCase` | `auth-invalid-token` |

`::` separators are treated as word boundaries for all non-default variants.

## Help Text

```rust
#[diagnostic(
    code(parse::failed),
    help("Check for syntax errors around line {line}")
)]
```

Help text appears in error introspection and generated documentation.

## HTTP Status Codes

Override default status code mapping at the variant level. Accepts either a raw integer or a named `http::StatusCode` constant:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum ApiError {
    #[error("Rate limit exceeded")]
    #[diagnostic(code(api::rate_limit_exceeded))]
    #[http_status(::http::StatusCode::TOO_MANY_REQUESTS)]
    RateLimitExceeded {
        /// Retry after seconds
        #[extension]
        retry_after: u32,
    },

    #[error("Resource not found")]
    #[diagnostic(code(api::not_found))]
    #[http_status(::http::StatusCode::NOT_FOUND)]
    NotFound {
        /// Resource identifier
        #[extension]
        resource_id: String,
    },

    #[error("Internal error")]
    #[diagnostic(code(api::internal))]
    #[http_status(500)]  // Raw integers also accepted
    Internal,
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

## HTTP Headers

Mark fields to be returned as HTTP response headers using `#[http_header("Header-Name")]`:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum RateLimitError {
    #[error("Rate limit exceeded")]
    #[diagnostic(code(api::rate_limit_exceeded))]
    #[http_status(429)]
    Exceeded {
        #[http_header("Retry-After")]
        retry_after: u64,

        #[http_header("X-RateLimit-Remaining")]
        remaining: u32,
    },
}
```

**Header name validation:**

Header names are validated at compile time against RFC 7230. Only valid token characters are allowed: alphanumeric and `!#$%&'*+-.^_`|~`. Invalid names produce a clear compile error.

**Supported field types:**

- Integer types: `u16`, `u32`, `u64`, `i16`, `i32`, `i64`
- `bool` (produces `"true"` or `"false"`)
- `http::HeaderValue` (used directly)

Types like `String` are intentionally unsupported since they may contain characters invalid in header values.

**Behavior:**
- Headers are automatically set when using [`ErrorLayer`](./tower.md)
- For `Option<T>` fields, the header is only included when the value is `Some`
- Header names are lowercased in the response (HTTP headers are case-insensitive)

**Optional header fields:**
```rust
#[error("Quota warning")]
#[diagnostic(code(api::quota_warning))]
QuotaWarning {
    #[http_header("X-RateLimit-Remaining")]
    remaining: Option<u32>,  // Header omitted when None
},
```

## JSON-RPC Error Codes

Override the default JSON-RPC error code (-32000) at the variant level:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum JsonRpcError {
    #[error("Parse error")]
    #[diagnostic(code(rpc::parse_error))]
    #[jsonrpc_code(-32700)]
    ParseError,

    #[error("Invalid params")]
    #[diagnostic(code(rpc::invalid_params))]
    #[jsonrpc_code(-32602)]
    InvalidParams {
        #[extension]
        param_name: String,
    },

    #[error("Server error")]
    #[diagnostic(code(rpc::server_error))]
    ServerError,  // Uses default -32000
}
```

**Standard JSON-RPC error codes:**
- `-32700`: Parse error
- `-32600`: Invalid Request
- `-32601`: Method not found
- `-32602`: Invalid params
- `-32603`: Internal error
- `-32000` to `-32099`: Server error (available for application use)

The `#[jsonrpc_code]` attribute works on both enum variants and struct errors.

## From Attribute

Use `#[from]` to automatically generate `From<T>` implementations for error conversion:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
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

#[derive(Debug, Error, Diagnostic)]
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

#[derive(Debug, Error, Diagnostic)]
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

#[derive(Debug, Error, Diagnostic)]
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
- `to_json(&config)` / `to_graphql(&config)` - Uses inner error's code, message, and fields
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

Struct errors support all the same features as enum variants, including field interpolation and transparent wrapping:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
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
- `Option<T>` - Optional fields (omitted from output when `None`)
- `Vec<T>` - Lists
- Custom types implementing `serde::Serialize`

## Related Documentation

- **[Output Formats](./formats.md)** - Output format specifications
- **[Introduction](./index.md)** - Main library documentation
