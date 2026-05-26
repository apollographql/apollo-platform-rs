---
type: feat
description: route `unix://` requests through `HttpClient`
---

`HttpClient` now supports sending requests over Unix domain sockets. Build a
`unix://` URI with the `unix_uri` helper:

```rust
use apollo_http_client::unix_uri;

let uri = unix_uri("/var/run/app.sock")?
    .path_and_query("/health")
    .build()?;
// Send `uri` through `HttpClient` like any other request URI.
# Ok::<(), Box<dyn std::error::Error>>(())
```

On non-Unix, attempting to send a `unix://` request returns a
`HttpClientError::UnsupportedScheme` error.

Metrics and spans for `unix://` requests carry the socket path in
`server.address` per the OTel semantic conventions.
