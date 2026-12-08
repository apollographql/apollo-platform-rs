---
type: fix
description: a very large recovery_ttl no longer crashes on the first unhealthy report, and readiness recovery follows Tokio time
---

A `recovery_ttl` of several hundred years panicked the first time a readiness indicator was
reported unhealthy. A `recovery_ttl` that large now means the indicator never recovers on a timer:
it stays unhealthy until the component clears it.

Recovery now measures `recovery_ttl` with `tokio::time::Instant`, so a test can pause and advance
Tokio time to make an indicator recover.
