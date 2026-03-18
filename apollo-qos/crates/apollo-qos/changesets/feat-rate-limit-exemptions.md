---
type: feat!
description: allow exempting requests from rate limits
---

Adds a `RateLimitKey` variant, `Exempt`, which can be returned from the key
function to exempt a request from rate limits. Additionally, requests can be
exempted from rate limits by returning `None` from the key function.
