# apollo-errors-rs

**Part of the Apollo platform architecture** - structured error handling with automatic format conversion and introspection.

## Why This Exists

Products need to return structured errors in multiple formats (GraphQL JSON, JSON, HTML, plain text). Manual format conversion is error-prone and no shared error handling infrastructure across Apollo products leads to inconsistent error codes and formats.

## Key Idea

Define errors once, render anywhere.

```rust
use apollo_errors::{Error, FormatConfig};
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum AuthError {
    #[error("Authentication failed for user {username}")]
    #[diagnostic(code(auth::failed))]
    #[http_status(401)]
    Failed {
        #[extension]
        username: String,
    },
}

// Use it
let error = AuthError::Failed {
    username: "alice".to_string(),
};

let config = FormatConfig::default();

// Renders in any format
let json = error.to_json(&config)?;        // {"error": "auth::failed", "username": "alice"}
let graphql = error.to_graphql(&config)?;  // {"message": "...", "extensions": {"code": "auth::failed", ...}}
let html = error.to_html(&config);         // <div class="error">...</div>
let status = error.http_status();          // 401
```

Errors carry metadata (codes, status, fields) and render to multiple formats. Works seamlessly with Tower middleware for HTTP services.

## What This Unlocks

**Consistent errors across products:**
Define errors once, reuse across multiple Apollo products with same codes and introspection.

**Multi-client support:**
Same error definition works for GraphQL clients, JSON APIs, browsers, and CLI tools.

**Automatic documentation:**
Runtime introspection of all errors in an application enables automatic documentation generation - error catalogs stay in sync with code.

## Learn More

- **[Macro Usage](./error-types.md)** - Complete reference for using the derive macro
- **[Output Formats](./formats.md)** - Output format specifications
- **[Tower Layer](./tower.md)** - HTTP middleware for content negotiation
- **[Registration & Introspection](./registration.md)** - Error introspection and catalog generation

## Related Documentation

- [GraphQL Error Specification](https://spec.graphql.org/October2021/#sec-Errors) - GraphQL JSON format requirements
- [linkme](https://docs.rs/linkme/) - Distributed static collection for registration
- [miette](https://docs.rs/miette/) - Rich error diagnostics and help text
