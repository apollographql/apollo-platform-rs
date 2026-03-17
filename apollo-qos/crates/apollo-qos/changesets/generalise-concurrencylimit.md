---
type: feat!
description: generalise `ConcurrencyLimitLayer` request/response type
---

The `ConcurrencyLimitLayer` previously required the inner service to accept
`http::Request` and return `http::Response`. The implementation doesn't rely
on anything HTTP-specific, so the request and response are now allowed to be
_any_ type.
