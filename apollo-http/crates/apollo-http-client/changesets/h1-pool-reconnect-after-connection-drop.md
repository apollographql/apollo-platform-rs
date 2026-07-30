---
type: fix
description: H1 connection pool reconnects after the server closes the connection
---

When the server closed the TCP connection (e.g. by sending `Connection: close`
while the connection was held in the pool), the next request returned an error
from `poll_ready` instead of transparently reconnecting.

The pool now detects the stale connection before dispatching the request and
establishes a fresh one automatically. Callers see no change in behaviour for
healthy connections.
