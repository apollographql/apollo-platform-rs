# Tower Layer

Tower middleware for HTTP error handling with content negotiation.

## What It Does

`ErrorLayer` is a Tower middleware that intercepts service errors and renders them as HTTP responses based on the `Accept` header. Converts any `std::error::Error` into properly formatted HTTP responses (JSON, GraphQL, HTML, or plain text).

## Basic Usage

```rust
use apollo_errors::tower_http::ErrorLayer;
use tower::ServiceBuilder;

let service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    .service(my_service);
```

When `my_service` returns an error, `ErrorLayer` intercepts it and:
1. Reads the `Accept` header
2. Negotiates the best renderer
3. Renders the error using `HeapErrorExt`
4. Sets appropriate HTTP status code and `Content-Type` header
5. Returns formatted error response

## How It Works

```mermaid
sequenceDiagram
    participant Client
    participant ErrorLayer
    participant Service
    participant Registry

    Client->>ErrorLayer: Request (Accept: application/json)
    ErrorLayer->>ErrorLayer: Extract Accept header
    ErrorLayer->>Service: Forward request
    Service->>ErrorLayer: Error
    ErrorLayer->>ErrorLayer: Negotiate renderer (JSON)
    ErrorLayer->>Registry: Call HeapErrorExt::to_json()
    Registry->>Registry: Downcast to concrete type
    Registry->>ErrorLayer: JSON value
    ErrorLayer->>ErrorLayer: Get HTTP status code
    ErrorLayer->>ErrorLayer: Build response
    ErrorLayer->>Client: 500 application/json
```

## Content Negotiation

Default mappings:

| Accept Header | Renderer | Content-Type |
|---------------|----------|--------------|
| `application/json` | JSON | `application/json` |
| `application/graphql-response+json` | GraphQL | `application/graphql-response+json` |
| `text/html` | HTML | `text/html` |
| `text/plain` | Text | `text/plain` |
| Not specified or `*/*` | JSON (default) | `application/json` |

Supports quality values (q-values) for precedence:

```http
Accept: application/json;q=0.8, text/html;q=0.9
```

HTML chosen (higher quality value).

## Custom Configuration

```rust
use apollo_errors::tower_http::{ErrorLayer, NegotiationConfig, Renderer};

// Map application/json to GraphQL renderer for legacy clients
let config = NegotiationConfig::new()
    .with_mapping("application/json", Renderer::GraphQL)
    .with_fallback(Renderer::Text);

let layer = ErrorLayer::with_config(config);
```

## Response Format

The layer wraps errors in GraphQL-style response envelopes when using the GraphQL renderer:

**GraphQL renderer:**
```json
{
  "errors": [{
    "message": "Invalid port",
    "extensions": {
      "code": "CONFIG_INVALID_PORT",
      "port": 8080
    }
  }]
}
```

**JSON renderer:**
```json
{
  "error": "CONFIG_INVALID_PORT",
  "message": "Invalid port",
  "port": 8080
}
```

## HTTP Status Codes

Uses `http_status()` from error implementations:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum ApiError {
    #[error("Not found")]
    #[diagnostic(code(api::not_found))]
    #[http_status(404)]
    NotFound,
}
```

Defaults to 500 if not specified.

## Error Handling Guarantee

`ErrorService` never returns an error - it converts service errors to HTTP responses. The service type is:

```rust
type Error = std::convert::Infallible;
```

This makes error handling predictable in Tower middleware stacks.

## Related Documentation

- **[Output Formats](./formats.md)** - Error output format specifications
- **[Macro Implementation](./macro.md)** - How HeapErrorExt works
- **[Introduction](./index.md)** - Main library documentation