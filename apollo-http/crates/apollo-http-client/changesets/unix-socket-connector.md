---
type: feat!
description: groundwork for Unix domain socket connections
---

Lays the groundwork for upcoming Unix domain socket support. This release adds
the connector and pool plumbing for both HTTP/1.1 and HTTP/2 over Unix sockets
but does not yet route `unix://` requests through `HttpClient` — that lands in
a subsequent release. No user-facing behaviour changes for callers using
`http://` or `https://` URIs.

Two new `HttpClientError` variants are added (Unix platforms only):

- `InvalidUnixSocketPath` — the `unix://` URI authority could not be hex-decoded
- `NonUtf8UnixSocketPath` — the decoded bytes are not valid UTF-8

Non-UTF-8 socket paths are not supported. The connector validates UTF-8 before
attempting to connect, and the new `unix_uri` constructor takes `&str`, making
non-UTF-8 paths unrepresentable through the supported API.

The `unix_uri(socket_path: &str)` helper is exported at the crate root and
returns an `http::uri::Builder` pre-configured with the `unix` scheme and the
encoded socket path. Callers set the request path with `.path_and_query(...)`
and `.build()` as usual. The encoding of the socket path into the URI authority
is an implementation detail; use this helper rather than constructing `unix://`
URIs by hand.

`HttpClientConfig::protocol` selects the HTTP version over UDS just as it does
over TCP: `Protocol::Http1` and `Protocol::Http2` produce HTTP/1.1 and HTTP/2
prior-knowledge connections respectively. `Protocol::Alpn` falls back to HTTP/1.1
over UDS (there is no TLS over a Unix socket and therefore no ALPN to negotiate),
matching how ALPN already falls back over plain HTTP.
