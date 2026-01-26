---
type: feat
description: introduce quality-of-service layers
---

Introduce the apollo-qos crate, initially providing:
- `TimeoutLayer`, aborting long-running requests
- `ConcurrencyLimitLayer`, protecting your service against excessive overall request volume
- `RateLimitLayer`, preventing abusive request volumes by individual clients
