---
type: feat
description: add JSON-RPC renderer to tower layer
---

The tower `ErrorLayer` now supports JSON-RPC 2.0 error responses via content negotiation.

Send `Accept: application/json-rpc` to receive errors in JSON-RPC 2.0 format:

```json
{
  "jsonrpc": "2.0",
  "error": {
    "code": -32000,
    "message": "Error message",
    "data": {
      "diagnostic_code": "error::code",
      "field": "value"
    }
  },
  "id": null
}
```

The `id` field is `null` since the request ID is not available at the HTTP layer.
