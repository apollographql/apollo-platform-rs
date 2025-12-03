# apollo-errors-rs

A comprehensive Rust error handling library that provides structured error types with automatic multi-format rendering, field-level redaction, and dynamic dispatch capabilities.

[![Crates.io](https://img.shields.io/crates/v/apollo-errors.svg)](https://crates.io/crates/apollo-errors)
[![Documentation](https://docs.rs/apollo-errors/badge.svg)](https://docs.rs/apollo-errors)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE)

## Features

- 🎯 **Multi-format rendering** - JSON, GraphQL, HTML, and plain text
- 🔒 **Field-level redaction** - Automatic PII/sensitive data redaction with multiple strategies
- 🔄 **Dynamic dispatch** - Error registry with wrapper type support (Box, Arc, Box<Arc>)
- 📊 **Diagnostic codes** - Integration with miette for rich diagnostics
- 🌐 **HTTP integration** - Tower HTTP middleware for automatic error response formatting
- 🔍 **Type introspection** - Runtime error catalog and metadata query

## Quick Start

Add to your `Cargo.toml`:

```toml
[dependencies]
apollo-errors = "0.1"
miette = "7.0"
```

Define structured errors with automatic rendering:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum AuthError {
    #[error("Invalid credentials for user {username} with password {password}")]
    #[diagnostic(code(auth::invalid_credentials), help("Check your username and password"))]
    InvalidCredentials {
        #[extension]
        username: String,

        #[extension]
        #[redact(password)]
        password: String,
    },

    #[error("Session expired at {expired_at}")]
    #[diagnostic(code(auth::session_expired))]
    #[http_status(401)]
    SessionExpired {
        #[extension]
        expired_at: String,

        #[extension]
        session_id: String,
    },
}
```

Use errors with automatic format conversion:

```rust
use apollo_errors::ErrorExt;

fn main() {
    let error = AuthError::InvalidCredentials {
        username: "alice".to_string(),
        password: "super-secret-password".to_string(),
    };

    // Display output with automatic redaction
    println!("{}", error);
    // Output: "Invalid credentials for user alice with password ********"

    // GraphQL format (password automatically redacted in extensions)
    let graphql = error.to_graphql();
    println!("{}", serde_json::to_string_pretty(&graphql).unwrap());
    // {
    //   "message": "Invalid credentials for user alice with password ********",
    //   "extensions": {
    //     "code": "AUTH_INVALID_CREDENTIALS",
    //     "username": "alice",
    //     "password": "********"
    //   }
    // }

    // JSON format
    let json = error.to_json();

    // HTML format
    let html = error.to_html();

    // Plain text
    let text = error.to_text();

    // HTTP status code
    let status = error.http_status(); // 500 (default)
}
```

## Architecture

apollo-errors uses a compile-time registry powered by [linkme](https://github.com/dtolnay/linkme) to enable dynamic dispatch without trait objects:

```mermaid
sequenceDiagram
    participant Dev as Developer
    participant Macro as derive(Error)
    participant Reg as Registry
    participant App as Application

    Dev->>Macro: Define MyError enum
    Macro->>Reg: Register via linkme
    Note over Reg: Compile-time registration

    App->>App: Create error instance
    App->>Reg: error.to_json()
    Reg->>Reg: Lookup TypeId<br/>Try T, Box, Arc...
    Reg->>Reg: Apply redaction
    Reg->>App: Return formatted output
```

**Key Features:**
- **Compile-time registry** - Zero runtime overhead for registration
- **Wrapper type support** - Works with `T`, `Box<T>`, `Arc<T>`, `Box<Arc<T>>`
- **Multi-format rendering** - JSON, GraphQL, HTML, and plain text
- **Automatic redaction** - Field-level PII protection

## Redaction Strategies

Protect sensitive data with field-level redaction:

| Strategy | Example Input | Example Output | Use Case |
|----------|--------------|----------------|----------|
| `none` | `"sensitive"` | `"sensitive"` | Public fields |
| `full` | `"sensitive"` | `"[REDACTED]"` | Completely hide |
| `password` | `"password123"` | `"********"` | Passwords |
| `email` | `"alice@example.com"` | `"a***e@example.com"` | Email addresses |
| `ip` | `"192.168.1.100"` | `"192.168.*.*"` | IP addresses |
| `url` | `"https://example.com/api/key"` | `"****/api/key"` | URLs |
| `last4` | `"4111111111111111"` | `"************1111"` | Credit cards |
| `first4` | `"4111111111111111"` | `"4111************"` | Bank accounts |
| `card` | `"4111-1111-1111-1111"` | `"4111-****-****-1111"` | Credit cards (formatted) |
| `fixed(n)` | `"secret"` | `"••••••"` (n chars) | Custom masking |

Usage:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum DataError {
    #[error("Authentication failed for {email}")]
    #[diagnostic(code(data::auth_failed))]
    AuthFailed {
        #[extension]
        email: String,  // No redaction

        #[extension]
        #[redact(password)]
        password: String,  // → "********" in Display and extensions

        #[extension]
        #[redact(partial)]
        api_key: String,  // → "a***y" in extensions

        #[extension]
        #[redact(last4)]
        credit_card: String,  // → "************1234" in extensions
    },
}
```

The `#[error]` attribute supports field interpolation with `{field_name}` syntax. Fields referenced in the error message are automatically redacted according to their `#[redact]` strategy in the Display output.

## Tower HTTP Integration

Automatically convert errors to HTTP responses with content negotiation:

```rust
use apollo_errors::tower_http::ErrorLayer;
use tower::{ServiceBuilder, ServiceExt};

async fn my_handler() -> Result<String, AuthError> {
    Err(AuthError::InvalidCredentials {
        username: "alice".to_string(),
        password: "secret".to_string(),
    })
}

let service = ServiceBuilder::new()
    .layer(ErrorLayer::new())  // Handles Accept header negotiation
    .service_fn(my_handler);

// Request with Accept: application/json → JSON response
// Request with Accept: text/html → HTML response
// Request with Accept: text/plain → Plain text response
// Default → GraphQL JSON response
```

## Error Catalog

Query registered errors at runtime:

```rust
use apollo_errors_core::get_all_errors;

// Get all registered error entries
let entries = get_all_errors();
for entry in entries {
    println!("Type: {}", entry.type_name);
    println!("Metadata: {:?}", entry.metadata);
}
```

## Dynamic Error Handling

Handle any error type dynamically:

```rust
use apollo_errors::ErrorExt;

fn process_error(error: Box<dyn std::error::Error>) {
    // Works with any std::error::Error
    let json = error.to_json();
    let graphql = error.to_graphql();

    // Unknown errors get sensible defaults
    // Known errors use registered renderers
}
```

## Wrapper Type Support

The registry automatically handles common wrapper types:

```rust
// All of these work automatically:
let error1 = MyError::Variant;           // Direct
let error2 = Box::new(MyError::Variant); // Boxed
let error3 = Arc::new(MyError::Variant); // Arc'd
let error4 = Box::new(Arc::new(MyError::Variant)); // Box<Arc<T>>

// All render correctly:
error1.to_json();
error2.to_json();
error3.to_json();
error4.to_json();
```

## Diagnostic Integration

Full integration with [miette](https://github.com/zkat/miette) for rich diagnostics:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum ParseError {
    #[error("Syntax error at line {line}")]
    #[diagnostic(
        code(parser::syntax_error),
        help("Check for unmatched braces"),
        url("https://docs.example.com/errors/syntax")
    )]
    SyntaxError {
        #[extension]
        line: usize,

        #[extension]
        column: usize,
    },
}
```

**Note:** Both `apollo_errors::Error` and `miette::Diagnostic` must be derived. The `Diagnostic` derive handles miette-specific features like `#[source_code]`, `#[label]`, and `#[related]`, while `Error` generates multi-format rendering with redaction.

## Performance

- **Zero-cost abstractions** - Registry built at compile time via linkme
- **No dynamic allocation** - Static dispatch for concrete types
- **Minimal overhead** - Registry lookup only for trait objects
- **Efficient redaction** - Copy-on-write for redacted values

## Examples

See the [examples](examples/) directory for complete examples:

- `basic.rs` - Basic error definition and rendering
- `redaction.rs` - Field-level redaction examples
- `tower.rs` - HTTP service integration
- `catalog.rs` - Runtime error introspection

## Crate Structure

- **`apollo-errors`** - Main facade crate with derive macro re-export and `ErrorExt` trait
- **`apollo-errors-core`** - Core types: `Error` trait, registry, redaction, and format types
- **`apollo-errors-derive`** - Procedural macro for code generation

## Comparison with Other Crates

| Feature | apollo-errors | thiserror | anyhow | eyre |
|---------|--------------|-----------|--------|------|
| Structured errors | ✅ | ✅ | ❌ | ❌ |
| Multi-format rendering | ✅ | ❌ | ❌ | ❌ |
| Field redaction | ✅ | ❌ | ❌ | ❌ |
| Dynamic dispatch | ✅ | ❌ | ✅ | ✅ |
| HTTP integration | ✅ | ❌ | ❌ | ❌ |
| Error registry | ✅ | ❌ | ❌ | ❌ |
| Diagnostic codes | ✅ | ❌ | ❌ | ❌ |

**Note**: apollo-errors requires `miette::Diagnostic` to be derived alongside `apollo_errors::Error`. The `Error` derive generates Display, std::error::Error, and multi-format rendering with automatic redaction. The `Diagnostic` derive (from miette) provides error codes and help text.

## License

Licensed under either of

 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

## Contributing

Contributions are welcome! Please see [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.
