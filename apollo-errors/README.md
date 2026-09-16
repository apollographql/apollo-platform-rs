# apollo-errors-rs

A comprehensive Rust error handling library that provides structured error types with automatic multi-format rendering and dynamic dispatch capabilities.

[![Crates.io](https://img.shields.io/crates/v/apollo-errors.svg)](https://crates.io/crates/apollo-errors)
[![Documentation](https://docs.rs/apollo-errors/badge.svg)](https://docs.rs/apollo-errors)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE)

## Features

- 🎯 **Multi-format rendering** - JSON, GraphQL, HTML, and plain text
- 🔄 **Dynamic dispatch** - Error registry with wrapper type support (`Box`, `Arc`, `Box<Arc>`)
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

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Invalid credentials for user {username}")]
    #[diagnostic(code(auth::invalid_credentials))]
    #[diagnostic(help("Check your username and password"))]
    InvalidCredentials {
        #[extension]
        username: String,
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
use apollo_errors::{ErrorExt, FormatConfig};

fn main() {
    let error = AuthError::InvalidCredentials {
        username: "alice".to_string(),
    };

    // Display output
    println!("{}", error);
    // Output: "Invalid credentials for user alice"

    let config = FormatConfig::default();

    // GraphQL format
    let graphql = error.to_graphql(&config).unwrap();
    println!("{}", serde_json::to_string_pretty(&graphql).unwrap());
    // {
    //   "message": "Invalid credentials for user alice",
    //   "extensions": {
    //     "code": "auth::invalid_credentials",
    //     "username": "alice"
    //   }
    // }

    // JSON format
    let json = error.to_json(&config).unwrap();

    // HTML format
    let html = error.to_html(&config);

    // Plain text
    let text = error.to_text(&config);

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
    App->>Reg: error.to_json(&config)
    Reg->>Reg: Lookup TypeId<br/>Try T, Box, Arc...
    Reg->>App: Return formatted output
```

**Key Features:**
- **Compile-time registry** - Zero runtime overhead for registration
- **Wrapper type support** - Works with `T`, `Box<T>`, `Arc<T>`, `Box<Arc<T>>`
- **Multi-format rendering** - JSON, GraphQL, HTML, and plain text

## Tower HTTP Integration

Automatically convert errors to HTTP responses with content negotiation:

```rust
use apollo_errors::tower_http::ErrorLayer;
use tower::{ServiceBuilder, ServiceExt};

async fn my_handler() -> Result<String, AuthError> {
    Err(AuthError::InvalidCredentials {
        username: "alice".to_string(),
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
use apollo_errors::error_catalog;

// Get all registered error entries
for entry in error_catalog() {
    println!("Type: {}", entry.type_name);
    for variant in entry.variants {
        println!("  Variant: {} - {}", variant.name, variant.message);
    }
}
```

## Dynamic Error Handling

Handle any error type dynamically:

```rust
use apollo_errors::{HeapErrorExt, FormatConfig};

fn process_error(error: Box<dyn std::error::Error>) {
    let config = FormatConfig::default();
    // Works with any std::error::Error
    let json = error.to_json(&config);
    let graphql = error.to_graphql(&config);

    // Unknown errors get sensible defaults
    // Known errors use registered renderers
}
```

## Wrapper Type Support

The registry automatically handles common wrapper types:

```rust
use apollo_errors::FormatConfig;

let config = FormatConfig::default();

// All of these work automatically:
let error1 = MyError::Variant;           // Direct
let error2 = Box::new(MyError::Variant); // Boxed
let error3 = Arc::new(MyError::Variant); // Arc'd
let error4 = Box::new(Arc::new(MyError::Variant)); // Box<Arc<T>>

// All render correctly:
error1.to_json(&config);
error2.to_json(&config);
error3.to_json(&config);
error4.to_json(&config);
```

## Diagnostic Integration

Full integration with [miette](https://github.com/zkat/miette) for rich diagnostics:

```rust
use apollo_errors::Error;
use miette::SourceSpan;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("Syntax error at position")]
    #[diagnostic(
        code(parser::syntax_error),
        help("Check for unmatched braces"),
        url("https://docs.example.com/errors/syntax")
    )]
    SyntaxError {
        #[source_code]
        src: String,

        #[label("here")]
        pos: SourceSpan,

        #[extension]
        line: usize,
    },
}
```

## Performance

- **Zero-cost abstractions** - Registry built at compile time via linkme
- **No dynamic allocation** - Static dispatch for concrete types
- **Minimal overhead** - Registry lookup only for trait objects

## Examples

See the [examples](examples/) directory for complete examples:

- `basic.rs` - Basic error definition and rendering
- `tower.rs` - HTTP service integration
- `catalog.rs` - Runtime error introspection

## Crate Structure

- **`apollo-errors`** - Main crate with `Error` trait, registry, format types, and `ErrorExt` trait
- **`apollo-errors-derive`** - Procedural macro for code generation

## Comparison with Other Crates

| Feature | apollo-errors | thiserror | anyhow | eyre |
|---------|--------------|-----------|--------|------|
| Structured errors | ✅ | ✅ | ❌ | ❌ |
| Multi-format rendering | ✅ | ❌ | ❌ | ❌ |
| Dynamic dispatch | ✅ | ❌ | ✅ | ✅ |
| HTTP integration | ✅ | ❌ | ❌ | ❌ |
| Error registry | ✅ | ❌ | ❌ | ❌ |
| Diagnostic codes | ✅ | ❌ | ❌ | ❌ |

## License

Licensed under either of

 * Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

## Contributing

Contributions are welcome! Please see [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.
