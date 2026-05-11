---
type: feat!
description: groundwork for Unix domain socket connections
---

Lays the groundwork for upcoming Unix domain socket support. This release adds
the connector and pool plumbing for HTTP/1.1 over Unix sockets but does not yet
route `unix://` requests through `HttpClient` — that lands in a subsequent
release. No user-facing behaviour changes for callers using `http://` or
`https://` URIs.

A new `HttpClientError::InvalidUnixSocketPath` variant is added (Unix platforms
only) for cases where a `unix://` URI authority cannot be hex-decoded into a
socket path.

When Unix socket routing lands, `unix://` URIs will hex-encode the socket path
bytes into the URI authority — `/var/run/app.sock` becomes
`unix://2f7661722f72756e2f6170702e736f636b/`. This convention matches
`hyperlocal` and `bollard` and is the only encoding that fits cleanly through
`http::Uri`'s authority validation, which rejects both `/` and percent-encoded
`%2F`.
