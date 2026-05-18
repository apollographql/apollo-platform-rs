---
type: feat!
description: route outbound HTTP and HTTPS requests through a proxy server
---

Set `proxy.url` in `HttpClientConfig` to route all outbound connections through
a proxy. HTTP requests are forwarded through the proxy; HTTPS requests are
tunnelled via `CONNECT`.

```yaml
proxy:
  url: "http://proxy.corp.example.com:3128"
```

Basic authentication is supported via credentials embedded in the URL. The
password is never written to debug output or logs. Use env-var expansion to
keep credentials out of configuration files:

```yaml
proxy:
  url: "http://user:${PROXY_PASSWORD}@proxy.corp.example.com:3128"
```

A non-200 response to a `CONNECT` request surfaces as a new
`HttpClientError::ProxyTunnel { status }` variant.

**Breaking change:** `HttpClientError` is now marked `#[non_exhaustive]` so
future variants can be added without further breaking changes. Exhaustive
`match` arms on `HttpClientError` must add a wildcard `_` arm.
