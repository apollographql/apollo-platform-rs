---
type: feat!
description: groundwork for Unix domain socket connections
---

Lays the groundwork for upcoming Unix domain socket support. This release adds
the connector and pool plumbing for both HTTP/1.1 and HTTP/2 over Unix sockets
but does not yet route `unix://` requests through `HttpClient` — that lands in
a subsequent release.

Unix domain socket paths are not directly supported by the `http::Uri` API,
so apollo-http-client uses an encoding scheme. You can build an `http::Uri`
for a unix domain socket path using the new `unix_uri(path: &str)` function.
This helper is the only supported way to create unix domain socket URLs.

Non-UTF-8 socket paths are not supported. Two new `HttpClientError`
variants are added:

- `InvalidUnixSocketPath` — the `unix://` URI authority was not valid UTF-8
- `NonUtf8UnixSocketPath` — the decoded bytes are not valid UTF-8

`HttpClientConfig::protocol` selects the HTTP version over UDS just as it does
over TCP. ALPN always uses HTTP/1.1, because there is no TLS for UDS.
