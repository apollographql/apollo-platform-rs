---
type: fix
description: H2 connection pool reconnects after the remote closes the connection
---

When the remote sent GOAWAY or closed the TCP connection while an H2
connection was held in the pool, the next request returned a
`ChannelClosed` error instead of transparently reconnecting.

The pool now detects the stale connection before dispatching the request
and establishes a fresh one automatically. Callers see no change in
behaviour for healthy connections.
