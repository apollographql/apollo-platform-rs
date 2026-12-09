---
type: fix
description: readiness recovery starts at the report and follows Tokio time
---

The recovery window now starts when `report_unhealthy` is called. It used to start at the next
readiness check, so an indicator could recover up to one probe interval late. If the window has
already ended by the next check, that check answers ready, and the unhealthy and recovered
transitions and logs are still recorded.

Recovery measures `recovery_ttl` with `tokio::time::Instant`, so a test can pause and advance Tokio
time to make an indicator recover. Pausing time needs Tokio's `test-util` feature in your
dev-dependencies.
