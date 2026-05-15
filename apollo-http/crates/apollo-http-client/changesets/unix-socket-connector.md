---
type: feat!
description: groundwork for Unix domain socket connections
---

Lays the groundwork for upcoming Unix domain socket support. This release adds
the connector and pool plumbing for HTTP/1.1 over Unix sockets but does not yet
route `unix://` requests through `HttpClient` — that lands in a subsequent
release. No user-facing behaviour changes for callers using `http://` or
`https://` URIs.

Two new `HttpClientError` variants are added (Unix platforms only):

- `InvalidUnixSocketPath` — the `unix://` URI authority could not be hex-decoded
- `NonUtf8UnixSocketPath` — the decoded bytes are not valid UTF-8

Non-UTF-8 socket paths are not supported. The connector validates UTF-8 before
attempting to connect, and the upcoming `unix_uri` constructor takes `&str`,
making non-UTF-8 paths unrepresentable through the supported API.

When Unix socket routing lands, `unix://` URIs will hex-encode the socket path
bytes into the URI authority — `/var/run/app.sock` becomes
`unix://2f7661722f72756e2f6170702e736f636b/`. This is the only encoding that
fits cleanly through `http::Uri`'s authority validation, which rejects both `/`
and percent-encoded `%2F`.
