---
type: fix
description: handle telemetry shutdown correctly in single-threaded tokio runtimes
---

Previously, calling `shutdown()` in a single-threaded tokio runtime (common in
test environments) could panic because `block_in_place` is not supported in that
context. Now the shutdown logic detects the runtime flavor and does not use `block_in_place` within a current thread runtime. 