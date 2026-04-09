---
type: feat
description: add apollo-http-client with hyper-based HTTP client and OTel metrics
---

Introduces `apollo-http-client`, a Tower `Service` for sending HTTP requests with
full OpenTelemetry instrumentation following the HTTP client semantic conventions.

Key capabilities:
- Protocol selection: HTTP/1.1, HTTP/2, or automatic ALPN negotiation
- Per-host connection pooling with configurable idle timeouts and keep-alive
- OTel metrics: `active_requests`, `request.duration`, `request/response.body.size`,
  `open_connections`, `connection.duration` — body size metrics are opt-in per spec
- OTel spans: standard client span attributes; opt-in attributes (headers, body size,
  user agent, network transport) configurable via `HttpClientConfig`
- TLS via rustls with native certificate roots; `danger_accept_invalid_certs` for testing
- RAII guards ensure metrics fire on success, error, and future cancellation