# How the Macro Works

Internal design of the `#[derive(apollo_errors::Error)]` macro - parsing, code generation, and registration.

## Overview

The macro processes error definitions in three stages:

1. **Parse** - Extract error structure, variants, fields, and attributes from Rust AST
2. **Transform** - Convert parsed data into intermediate representation with validation
3. **Generate** - Serialize intermediate representation to Rust code (trait impl + registration)

```mermaid
sequenceDiagram
    participant Compiler
    participant Parser
    participant IR as Intermediate Rep
    participant CodeGen

    Compiler->>Parser: #[derive(apollo_errors::Error)]
    Parser->>IR: Raw model (TryInto)
    IR->>IR: Validate
    IR->>CodeGen: Validated IR (TryInto)
    CodeGen->>Compiler: Generated code + linkme registration
```

Conversions between stages use `TryInto` - parsing can fail, transformation validates and can reject invalid error definitions.

## Stage 1: Parse Raw Model

Uses `syn` to parse the Rust AST and extract:

**Error metadata:**
- Enum/struct name and visibility
- `#[diagnostic(code(...))]` attributes for error codes
- `#[http_status(...)]` for custom status codes
- Help text from miette attributes

**Variant information:**
- Variant names and field structures
- Error messages from `#[error("...")]`
- Per-variant diagnostic codes

**Extension fields:**
- Fields marked with `#[extension]`
- Field names (automatically converted to camelCase for output)
- Redaction settings from `#[redact(...)]` attribute
- Field types for serialization

**Source fields:**
- Fields marked with `#[source]`
- Excluded from extension output but available in error chain

## Stage 2: Intermediate Representation

Parsed data is transformed into a validated intermediate representation:

**ErrorDefinition:**
- Validated error codes (hierarchical structure)
- Computed public error codes (SCREAMING_SNAKE_CASE)
- HTTP status code mappings
- Help text with field interpolation

**FieldDefinition:**
- Resolved field names (snake_case -> camelCase conversion)
- Type information for serialization
- Redaction strategies
- Field roles (extension, source, label, etc.)

**Validation:**
- Error codes follow `{product}::{component}::{error}` format
- Field names are valid identifiers
- Redaction strategies are valid
- All variants have diagnostic codes

## Stage 3: Code Generation

Generates Rust code from intermediate representation:

**Generated trait implementations:**
```rust
// Display trait with field interpolation and redaction
impl std::fmt::Display for MyError { /* ... */ }

// Standard error trait with source chaining
impl std::error::Error for MyError { /* ... */ }

// Apollo error trait with format rendering
// (calls miette::Diagnostic methods at runtime for code/help)
impl apollo_errors::Error for MyError {
    fn to_json(&self) -> Result<serde_json::Value, serde_json::Error> { /* ... */ }
    fn to_graphql(&self) -> Result<serde_json::Value, serde_json::Error> { /* ... */ }
    fn to_text(&self) -> String { /* ... */ }
    fn to_html(&self) -> String { /* ... */ }
    fn to_debug(&self) -> String { /* ... */ }
    fn http_status(&self) -> u16 { /* ... */ }
}
```

**Note:** The `miette::Diagnostic` trait must be derived separately using `#[derive(miette::Diagnostic)]`. Our macro does not generate the Diagnostic implementation.

**Registry registration via linkme:**
```rust
#[linkme::distributed_slice(ERROR_REGISTRY)]
static ENTRY: ErrorRegistryEntry = ErrorRegistryEntry {
    type_id: TypeId::of::<MyError>(),
    type_name: "MyError",
    metadata: /* error codes, variants, fields */,
    render_json: /* function pointer */,
    render_graphql: /* function pointer */,
    render_html: /* function pointer */,
    render_text: /* function pointer */,
    render_debug: /* function pointer */,
    http_status: /* function pointer */,
};
```

Format renderers apply:
- Field name case conversion (snake_case -> camelCase)
- Redaction rules
- JSON serialization for field values

## Runtime Flow

**When `ErrorExt` is called on concrete types:**
1. User calls `error.to_graphql()` on a concrete error type
2. `ErrorExt` (blanket implementation for `E: std::error::Error + 'static`) consults `ERROR_REGISTRY`
3. Registry downcasts to concrete type using TypeId matching
4. Calls generated `apollo_errors::Error` implementation
5. Returns formatted error with applied redaction

**When `HeapErrorExt` is called on heap-allocated types:**
1. Service returns `Box<dyn std::error::Error + Send + Sync>` or `Arc<dyn std::error::Error + Send + Sync>`
2. User calls `error.to_graphql()` (or other format method)
3. `HeapErrorExt` unwraps the heap allocation to `&dyn std::error::Error`
4. Checks for nested wrappers (e.g., `Box<Arc<T>>`) and unwraps them
5. Consults `ERROR_REGISTRY` with the inner error
6. Returns formatted error with applied redaction, or falls back to generic formatting

## Key Design Choices

**Three-trait design:**
- `ErrorExt` - Blanket implementation for concrete error types with `'static` bound. Uses TypeId-based registry lookup.
- `HeapErrorExt` - Implementation for heap-allocated errors (`Box<dyn Error + Send + Sync>`, `Arc<dyn Error + Send + Sync>`). Handles unwrapping and nested wrappers before registry lookup. Needed because heap-allocated trait objects don't have `'static` bounds.
- `apollo_errors::Error` - Generated by macro, provides actual format rendering logic.

This design allows any error to be formatted without explicit trait bounds, whether concrete or heap-allocated.

**linkme for registration:**
Errors are automatically registered at compile time using linkme's distributed slice pattern. Each error type adds itself to a global `ERROR_REGISTRY` without requiring manual registration calls. The registry stores function pointers for each format renderer, enabling dynamic dispatch based on TypeId matching.

**miette for diagnostics:**
Users must derive `miette::Diagnostic` alongside `apollo_errors::Error`. The `#[diagnostic(code(...))]` and `#[diagnostic(help(...))]` attributes are parsed by both derives - miette uses them for its Diagnostic implementation, and our Error trait calls `Diagnostic::code()` and `Diagnostic::help()` at runtime to include them in formatted output.

## Related Documentation

- **[Macro Usage](./error-types.md)** - Complete reference for using the derive macro
- **[Output Formats](./formats.md)** - Output format specifications
- **[Registration & Introspection](./registration.md)** - Error registry and introspection
- **[Introduction](./index.md)** - Main library overview