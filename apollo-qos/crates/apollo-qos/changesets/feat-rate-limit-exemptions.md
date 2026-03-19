---
type: feat!
description: allow exempting requests from rate limits
---

`RateLimitLayer` closures can now return an `Option<Key>`. Specifying `None` allows the limit to be bypassed completely.

This is useful for instance if you have different limits for unauthenticated vs authenticated users.
