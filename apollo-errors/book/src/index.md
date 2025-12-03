# apollo-errors-rs

**Part of the Apollo platform architecture** - structured error handling with automatic format conversion, redaction, and introspection.

## Why This Exists

Products need to return structured errors in multiple formats (GraphQL JSON, JSON, HTML, plain text) while protecting sensitive data. Manual format conversion and redaction is error-prone - easy to leak passwords, tokens, or internal paths. No shared error handling infrastructure across Apollo products leads to inconsistent error codes and formats.

## Key Idea

Define errors once, render anywhere - with automatic redaction.

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum AuthError {
    #[error("Authentication failed for user {username}")]
    #[diagnostic(code(auth::failed))]
    #[http_status(401)]
    Failed {
        #[extension]
        username: String,

        #[extension]
        #[redact(password)]  // Automatic redaction in all outputs
        password: String,
    },
}

// Use it
let error = AuthError::Failed {
    username: "alice".to_string(),
    password: "secret123".to_string(),
};

// Renders in any format - password automatically redacted
let json = error.to_json()?;        // {"error": "AUTH_FAILED", "username": "alice", "password": "********"}
let graphql = error.to_graphql()?;  // {"message": "...", "extensions": {"code": "AUTH_FAILED", ...}}
let html = error.to_html();         // <div class="error">...</div>
let status = error.http_status();   // 401
println!("{:?}", error);            // Debug output also redacts password
```

Errors carry metadata (codes, status, fields) and render to multiple formats with automatic redaction - including Debug output. Works seamlessly with Tower middleware for HTTP services.

## What This Unlocks

**Consistent errors across products:**
Define errors once, reuse across multiple Apollo products with same codes, redaction, and introspection.

**Security by default:**
Mark sensitive fields once with `#[redact(strategy)]` - automatic redaction in all formats.

**Multi-client support:**
Same error definition works for GraphQL clients, JSON APIs, browsers, and CLI tools.

**Automatic documentation:**
Runtime introspection of all errors in an application enables automatic documentation generation - error catalogs stay in sync with code.

## Learn More

- **[Macro Usage](./error-types.md)** - Complete reference for using the derive macro
- **[Macro Implementation](./macro.md)** - How the macro works internally
- **[Output Formats](./formats.md)** - Output format specifications
- **[Tower Layer](./tower.md)** - HTTP middleware for content negotiation
- **[Redaction](./redaction.md)** - Protecting sensitive data
- **[Registration & Introspection](./registration.md)** - Error introspection and catalog generation

## Related Documentation

- [GraphQL Error Specification](https://spec.graphql.org/October2021/#sec-Errors) - GraphQL JSON format requirements
- [linkme](https://docs.rs/linkme/) - Distributed static collection for registration
- [miette](https://docs.rs/miette/) - Rich error diagnostics and help text
