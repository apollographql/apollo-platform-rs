# Error Registration & Introspection

Automatic error registration and runtime introspection for documentation, tooling, and debugging.

## How Registration Works

Errors are automatically registered at compile time using linkme:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]  // Both derives required
pub enum QueryError {
    #[error("Invalid syntax")]
    #[diagnostic(code(apollo_router::query::syntax_error))]
    SyntaxError {
        #[extension]
        line: u32,
    },
}
```

**What happens at compile time:**
1. `#[derive(Error)]` and `#[derive(Diagnostic)]` macros run
2. Error metadata extracted (codes, fields, help text)
3. Entry added to `ERROR_REGISTRY` static via linkme
4. Downcasting handler registered for `Box<dyn Error>` conversion
5. Format renderers generated

**No runtime overhead** - registration happens during compilation.

## Error Introspection

Query all registered errors at runtime:

```rust
use apollo_errors_core::ERROR_REGISTRY;

// Iterate over all registered errors
for entry in ERROR_REGISTRY.iter() {
    println!("Type: {}", entry.type_name);
    println!("Metadata: {:?}", entry.metadata);
}
```

**Error metadata available:**
- Type name
- Error metadata (codes, variants, fields)
- Render functions for all formats

## Export Error Catalog

Export error registry as JSON for documentation or tooling:

```rust
use apollo_errors_core::get_all_errors_json;

let catalog = get_all_errors_json();
std::fs::write("error_catalog.json", serde_json::to_string_pretty(&catalog)?)?;
```


## Related Documentation

- **[Macro Usage](./error-types.md)** - Defining custom errors
- **[Output Formats](./formats.md)** - Error output formats
- **[Introduction](./index.md)** - Main library documentation