---
type: fix
description: reject a rate limit whose refill time is over about 292 years instead of panicking or miscounting
---

A `RateLimitConfig` whose `period` × `limit` came near 584 years made the rate limiter panic in
debug builds and enforce the wrong limit in release builds. Such a configuration now fails
validation with an error on `period` that names both values. Refill times up to about 292 years
work as before.
