---
type: feat
description: route `unix://` requests through `HttpClient`
---

`HttpClient` now sends requests over Unix domain sockets. Build the URI with
the `unix_uri` helper:

```rust
use apollo_http_client::unix_uri;

let uri = unix_uri("/var/run/app.sock")?
    .path_and_query("/health")
    .build()?;
// Send `uri` through `HttpClient` like any other request URI.
```

On non-Unix, sending a `unix://` request returns
`HttpClientError::UnsupportedScheme`.

`unix://` metrics and spans record the socket path as `server.address`.

Client spans now record `server.port` on every TCP request, including when the
port matches the scheme default (`80` for HTTP, `443` for HTTPS). Previous
releases omitted the attribute on default ports; the OTel HTTP client span
semconv marks it Required.
