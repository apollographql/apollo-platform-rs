---
type: test
description: add turmoil fault-injection tests for H2 and H1 connection pools
---

Adds an in-process regression harness covering the full connection lifecycle:
H2 and H1 reconnection after server-side drops, idle eviction and retention,
keep-alive ping timeout, TLS handshake failures, and proxy tunnel drops.

Tests run entirely in-process using turmoil's virtual network and clock — no
external dependencies, no real sockets, no real sleeps.
