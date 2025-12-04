# Error Registration & Introspection

Errors are automatically registered at compile time, enabling runtime introspection for documentation and tooling.

## Automatic Registration

When you derive `Error`, the error type is automatically registered:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Error, Diagnostic)]
pub enum QueryError {
    #[error("Invalid syntax")]
    #[diagnostic(code(query::syntax_error))]
    SyntaxError {
        #[extension]
        line: u32,
    },
}
```

No additional setup is required—registration happens at compile time with no runtime overhead.

## Querying the Error Catalog

Use `error_catalog()` to get all registered errors with their metadata:

```rust
use apollo_errors::error_catalog;

for entry in error_catalog() {
    println!("Error type: {}", entry.type_name);
    for variant in &entry.variants {
        println!("  Code: {}", variant.code);
        println!("  Message: {}", variant.message);
    }
}
```

This is useful for:
- Generating error documentation
- Building API specifications
- Creating error code references

## Related Documentation

- **[Defining Errors](./error-types.md)** - How to define error types
- **[Output Formats](./formats.md)** - JSON, GraphQL, HTML, and text output
