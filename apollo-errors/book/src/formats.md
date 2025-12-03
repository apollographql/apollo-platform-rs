# Error Output Formats

Detailed specifications for GraphQL JSON, JSON, plain text, and HTML error formats.

## Format Selection

The `ErrorExt` and `HeapErrorExt` traits provide format conversion methods:

```rust
use apollo_errors::ErrorExt;

// Works on concrete error types
let graphql = error.to_graphql();
let json = error.to_json();
let text = error.to_text();
let html = error.to_html();
```

```rust
use apollo_errors::HeapErrorExt;

// Works on heap-allocated errors (Box, Arc)
let boxed_error: Box<dyn std::error::Error + Send + Sync> = Box::new(my_error);
let graphql = boxed_error.to_graphql();
```

These traits use the error registry to downcast to concrete types and call their `apollo_errors::Error` implementation.

## GraphQL Format

```rust
let graphql_response = error.to_graphql();
```

### Generated Format

```json
{
  "message": "Query validation failed: Unknown field 'user' on type 'Query'",
  "extensions": {
    "code": "APOLLO_ROUTER_QUERY_VALIDATION_UNKNOWN_FIELD",
    "field": "user",
    "typeName": "Query",
    "line": 3,
    "column": 5
  }
}
```

### Structure

**Fields:**
- `message`: Human-readable error message from `#[error("...")]`
- `extensions`: Structured error data
  - `code`: Machine-readable error code (required)
  - Additional fields from `#[extension]` fields (with redaction applied)

**Note:** The generated format is a single GraphQL error object. To construct a full GraphQL response with `data`, `errors` array, `locations`, and `path`, you need to wrap this in your application layer.

## JSON Format

```rust
let json_response = error.to_json();
```

### Generated Format

```json
{
  "error": "APOLLO_ROUTER_QUERY_VALIDATION_UNKNOWN_FIELD",
  "message": "Query validation failed: Unknown field 'user' on type 'Query'",
  "field": "user",
  "typeName": "Query",
  "line": 3,
  "column": 5
}
```

### Structure

**Fields:**
- `error`: Machine-readable error code (required)
- `message`: Human-readable error message from `#[error("...")]`
- Additional fields from `#[extension]` fields (with redaction applied)

**Differences from GraphQL format:**
- Uses `error` field instead of `extensions.code`
- All extension fields are at the top level, not nested in `extensions`
- No wrapper `extensions` object

## Plain Text Format

```rust
let text_response = error.to_text();
```

### Generated Format

```
[APOLLO_ROUTER_QUERY_VALIDATION_UNKNOWN_FIELD] Query validation failed: Unknown field 'user' on type 'Query'
```

### Structure

Simple format: `[ERROR_CODE] message`

- Error code in brackets
- Error message from `#[error("...")]`
- Extension fields are not included in text output

## HTML Format

```rust
let html_response = error.to_html();
```

### Generated Format

```html
<div class="error">
<h3 class="error-code">APOLLO_ROUTER_QUERY_VALIDATION_UNKNOWN_FIELD</h3>
<p class="error-message">Query validation failed: Unknown field 'user' on type 'Query'</p>
<p class="error-help">Check the schema for available fields</p>
<dl class="error-extensions">
<dt>field</dt><dd>user</dd>
<dt>typeName</dt><dd>Query</dd>
<dt>line</dt><dd>3</dd>
<dt>column</dt><dd>5</dd>
</dl>
</div>
```

### Structure

Simple HTML fragment (not a complete document):
- Error code in `<h3>` with class `error-code`
- Error message in `<p>` with class `error-message`
- Help text in `<p>` with class `error-help` (if present)
- Extension fields in `<dl>` with class `error-extensions` (if present)

**Note:** This generates an HTML fragment, not a complete HTML document. Wrap it in your application's HTML template with appropriate `<html>`, `<head>`, and `<body>` tags.

## HTTP Status Codes

Use `#[http_status(code)]` attribute to set HTTP status codes:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum ApiError {
    #[error("Not found")]
    #[diagnostic(code(api::not_found))]
    #[http_status(404)]
    NotFound,

    #[error("Unauthorized")]
    #[diagnostic(code(api::unauthorized))]
    #[http_status(401)]
    Unauthorized,
}
```

Retrieve status code:
```rust
let status = error.http_status(); // 404 or 401
```

Default status code is 500 if not specified.


## Related Documentation

- **[Macro Usage](./error-types.md)** - Defining errors
- **[Redaction](./redaction.md)** - Protecting sensitive data
- **[Introduction](./index.md)** - Main library documentation