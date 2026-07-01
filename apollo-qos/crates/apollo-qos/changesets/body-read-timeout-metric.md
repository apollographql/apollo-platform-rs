---
type: feat
description: emit apollo.qos.body.read.timeout counter when a body read deadline fires
---

`RequestBodyReadTimeoutLayer` and `ResponseBodyReadTimeoutLayer` now increment an
`apollo.qos.body.read.timeout` counter each time a read deadline terminates a body stream.

The counter carries two attributes:

- `direction`: `"request"` (server-side) or `"response"` (client-side)
- `timeout.type`: `"per_chunk"` or `"total"`
