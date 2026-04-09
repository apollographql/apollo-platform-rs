---
type: feat
description: add HTTP server telemetry tower layer following OTel semantic conventions
---

`apollo-http-server` is a new crate providing a Tower `Layer` that instruments HTTP servers
with OpenTelemetry spans and metrics. Integrate via `ServiceBuilderExt::http_server_telemetry`.

Each request produces a `Server` span and four metrics:
- `http.server.request.duration`
- `http.server.active_requests`
- `http.server.request.body.size` (opt-in)
- `http.server.response.body.size` (opt-in)

Insert `HttpRoute` into request extensions to populate `http.route` and include the route
template in the span name. Insert `HttpConnectionInfo` to capture client and peer addresses.
