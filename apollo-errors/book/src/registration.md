# Error Registration & Introspection

Errors are automatically registered at compile time, enabling runtime introspection for documentation and tooling.

## Automatic Registration

When you derive `Error`, the error type is automatically registered in the error catalog:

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

## Querying the Error Catalog

Use `error_catalog()` to get all registered errors with their metadata:

```rust
use apollo_errors::error_catalog;

for entry in error_catalog() {
    println!("Error type: {}", entry.type_name);
    for variant in &entry.variants {
        println!("  Code: {}", variant.code.default);
        println!("  Message: {}", variant.message);
    }
}
```

This is useful for:
- Generating error documentation
- Building API specifications
- Creating error code references

## Code Variants

`variant.code` is a `CodeMetadata` struct exposing all pre-computed case variants:

```rust
let code = &variant.code;

code.default;         // "config::invalid_port"
code.screaming_snake; // "CONFIG_INVALID_PORT"
code.camel;           // "configInvalidPort"
code.pascal;          // "ConfigInvalidPort"
code.kebab;           // "config-invalid-port"
```

When the catalog is serialized to JSON, `code` is an object:

```json
{
  "code": {
    "default": "config::invalid_port",
    "screamingSnake": "CONFIG_INVALID_PORT",
    "camel": "configInvalidPort",
    "pascal": "ConfigInvalidPort",
    "kebab": "config-invalid-port"
  }
}
```

## Related Documentation

- **[Defining Errors](./error-types.md)** - How to define error types
- **[Output Formats](./formats.md)** - JSON, GraphQL, HTML, and text output
