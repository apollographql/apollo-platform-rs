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
    ErrorLayer->>Registry: Call HeapErrorExt::to_json(&config)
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
| `application/json-rpc` | JsonRpc | `application/json-rpc` |
| `text/html` | HTML | `text/html` |
| `text/plain` | Text | `text/plain` |
| Not specified or `*/*` | JSON (default) | `application/json` |

Supports quality values (q-values) for precedence:

```http
Accept: application/json;q=0.8, text/html;q=0.9
```

HTML chosen (higher quality value).

## Format Configuration

Each renderer has built-in defaults for how field names and error codes are formatted:

| Renderer | Field names | Error codes | Content-Type |
|----------|-------------|-------------|--------------|
| `GraphQL` | `camelCase` | `SCREAMING_SNAKE_CASE` | `application/graphql-response+json` |
| `Json` | `snake_case` | unchanged | `application/json` |
| `JsonRpc` | `snake_case` | unchanged | `application/json-rpc` |
| `Html` | `snake_case` | unchanged | `text/html` |
| `Text` | `snake_case` | unchanged | `text/plain` |

Use `NegotiationConfig::with_format_config` to override the defaults for a specific renderer.

## Response Format

Each renderer produces a different response structure, and the renderer's format defaults control how field names and error codes appear. Given this error type and default `ErrorLayer` setup:

```rust
use apollo_errors::tower_http::ErrorLayer;
use tower::ServiceBuilder;

#[derive(Debug, Error, Diagnostic)]
#[error("Invalid port: {port}")]
#[diagnostic(code(config::invalid_port))]
pub struct InvalidPortError {
    #[extension]
    pub port: u16,
    #[extension]
    pub config_file: String,
}

let service = ServiceBuilder::new()
    .layer(ErrorLayer::new())
    .service(my_service);
```

The response format is chosen from the `Accept` header with no additional configuration needed:

**GraphQL renderer** (`Accept: application/graphql-response+json`) — camelCase fields, `SCREAMING_SNAKE_CASE` code:
```json
{
  "errors": [{
    "message": "Invalid port: 8080",
    "extensions": {
      "code": "CONFIG_INVALID_PORT",
      "configFile": "/etc/app.toml",
      "port": 8080
    }
  }]
}
```

**JSON renderer** (`Accept: application/json`) — `snake_case` fields, unchanged code:
```json
{
  "error": "config::invalid_port",
  "message": "Invalid port: 8080",
  "config_file": "/etc/app.toml",
  "port": 8080
}
```

**JSON-RPC renderer** (`Accept: application/json-rpc`) — `snake_case` fields, unchanged code:
```json
{
  "jsonrpc": "2.0",
  "error": {
    "code": -32000,
    "message": "Invalid port: 8080",
    "data": {
      "diagnostic_code": "config::invalid_port",
      "config_file": "/etc/app.toml",
      "port": 8080
    }
  },
  "id": null
}
```

The `id` field is `null` since the request ID is not available at the HTTP layer.

**Text renderer** (`Accept: text/plain`) — extension fields are not included in text output:
```text
[config::invalid_port] Invalid port: 8080
```

**HTML renderer** (`Accept: text/html`) — `snake_case` fields, unchanged code:
```html
<div class="error">
<h3 class="error-code">config::invalid_port</h3>
<p class="error-message">Invalid port: 8080</p>
<div class="error-extensions">
<div class="error-field"><span class="field-name">config_file:</span> <span class="field-value">/etc/app.toml</span></div>
<div class="error-field"><span class="field-name">port:</span> <span class="field-value">8080</span></div>
</div>
</div>
```

## Custom Configuration

The examples below use this error type:

```rust
#[derive(Debug, Error, Diagnostic)]
#[error("Invalid port: {port}")]
#[diagnostic(code(config::invalid_port))]
pub struct InvalidPortError {
    #[extension]
    pub port: u16,
    #[extension]
    pub config_file: String,
}
```

### Mapping Media Types

Use `with_mapping` to route a media type to a different renderer. Here, `Accept: application/json` is routed to the GraphQL renderer — useful for legacy clients that don't send the GraphQL-specific content type:

```rust
use apollo_errors::tower_http::{ErrorLayer, NegotiationConfig, Renderer};

let config = NegotiationConfig::new()
    .with_mapping("application/json", Renderer::GraphQL)
    .with_fallback(Renderer::Text);

let layer = ErrorLayer::with_config(config);
```

A client sending `Accept: application/json` now receives:

```json
{
  "errors": [{
    "message": "Invalid port: 8080",
    "extensions": {
      "code": "CONFIG_INVALID_PORT",
      "configFile": "/etc/app.toml",
      "port": 8080
    }
  }]
}
```

### Overriding Format Defaults

Use `with_format_config` to override the field and code format for a specific renderer without changing which renderer handles a media type:

```rust
use apollo_errors::tower_http::{ErrorLayer, NegotiationConfig, Renderer};
use apollo_errors::{FormatConfig, FieldCase, CodeCase};

let config = NegotiationConfig::new()
    .with_format_config(Renderer::Json, FormatConfig {
        field_case: FieldCase::PascalCase,
        code_case: CodeCase::ScreamingSnakeCase,
    });

let layer = ErrorLayer::with_config(config);
```

A client sending `Accept: application/json` now receives:

```json
{
  "error": "CONFIG_INVALID_PORT",
  "message": "Invalid port: 8080",
  "ConfigFile": "/etc/app.toml",
  "Port": 8080
}
```

## HTTP Status Codes

Uses `http_status()` from error implementations:

```rust
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Not found")]
    #[diagnostic(code(api::not_found))]
    #[http_status(404)]
    NotFound,
}
```

Defaults to 500 if not specified.

## HTTP Headers

Fields marked with `#[http_header("Header-Name")]` are automatically set as response headers. Supported field types are integers (`u16`, `u32`, `u64`, `i16`, `i32`, `i64`), `bool`, and `http::HeaderValue`:

```rust
#[derive(Debug, Error, Diagnostic)]
pub enum RateLimitError {
    #[error("Rate limit exceeded")]
    #[diagnostic(code(api::rate_limit_exceeded))]
    #[http_status(429)]
    Exceeded {
        #[http_header("Retry-After")]
        retry_after: u64,

        #[http_header("X-RateLimit-Remaining")]
        remaining: u32,
    },
}
```

When this error is rendered, the response includes:

```http
HTTP/1.1 429 Too Many Requests
Content-Type: application/json
Retry-After: 60
X-RateLimit-Remaining: 0

{"error":"api::rate_limit_exceeded","message":"Rate limit exceeded","retry_after":60,"remaining":0}
```

**Behavior:**
- Header names are validated at compile time against RFC 7230
- Headers are set alongside the `Content-Type` header
- `Option<T>` fields only set headers when the value is `Some`

## Error Handling Guarantee

`ErrorService` never returns an error - it converts service errors to HTTP responses. The service type is:

```rust
type Error = std::convert::Infallible;
```

This makes error handling predictable in Tower middleware stacks.

## Related Documentation

- **[Output Formats](./formats.md)** - Error output format specifications
- **[Introduction](./index.md)** - Main library documentation
