---
type: feat
description: emit `network.peer.*` on connection metrics when proxied
---

When a request is routed through a proxy, `http.client.open_connections` and
`http.client.connection.duration` now also carry `network.peer.address` and
`network.peer.port` set to the proxy host and port. `server.address` and
`server.port` continue to refer to the logical target.

This makes it possible to tell from telemetry alone whether a request went
through a proxy, which proxy was used, and whether a connect failure was
proxy-side or target-side. The attributes follow the OpenTelemetry HTTP
semantic conventions and are omitted on direct connections.
