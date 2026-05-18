---
type: feat
description: route `unix://` requests through `HttpClient`
---

`HttpClient` now dispatches `unix://` URIs over the Unix domain socket connector.
A single `HttpClient` instance can route `http://`, `https://`, and `unix://`
requests to the appropriate transport at call time — no per-target configuration
required, and the TCP and Unix connection pools remain independent.

Build the request URI with the existing `unix_uri` helper:

```rust
use apollo_http_client::unix_uri;

let uri = unix_uri("/var/run/app.sock")?
    .path_and_query("/health")
    .build()?;
// Send `uri` through `HttpClient` like any other request URI.
# Ok::<(), Box<dyn std::error::Error>>(())
```

On non-Unix platforms `HttpClient::new` still succeeds, and a subsequent
`unix://` request returns the new `HttpClientError::UnsupportedScheme`
variant rather than failing at construction.

OTel metrics and spans for `unix://` requests carry the decoded socket path
as `server.address` and omit `server.port`, matching the existing connection-
level attribute convention.
