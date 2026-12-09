---
type: fix
description: a very large recovery_ttl no longer crashes on the first unhealthy report, and readiness recovery follows Tokio time
---

A very large `recovery_ttl`, such as `Duration::MAX`, panicked the first time a readiness indicator
was reported unhealthy. A `recovery_ttl` that large now means the indicator never recovers on a
timer: it stays unhealthy until the component clears it.

The recovery window now starts when `report_unhealthy` is called. It used to start at the next
readiness check, so an indicator could recover up to one probe interval late. If the window has
already ended by the next check, that check answers ready, and the unhealthy and recovered
transitions and logs are still recorded.

Recovery measures `recovery_ttl` with `tokio::time::Instant`, so a test can pause and advance Tokio
time to make an indicator recover. Pausing time needs Tokio's `test-util` feature in your
dev-dependencies.
