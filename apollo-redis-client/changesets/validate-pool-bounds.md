---
type: fix
description: reject zero Redis timeouts and inconsistent pool bounds
---

Configuration parsing rejects zero connection or response timeouts and a pool
minimum idle count greater than its maximum size. Programmatically constructed
clients return an `InvalidClientConfig` error for these values before attempting
a connection. The minimum idle count may equal the maximum size.
