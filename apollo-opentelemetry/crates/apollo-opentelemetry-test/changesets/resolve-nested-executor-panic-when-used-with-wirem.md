---
type: fix
description: resolve nested executor panic when used with wiremock
---

Replaces `SimpleLogProcessor` with a custom `SyncLogProcessor` that avoids
using `futures_executor::block_on()`. This fixes panics that occurred when
`TelemetryContext` was used alongside libraries like wiremock that also
use `block_on()` internally, since `futures_executor` doesn't allow nested
`block_on()` calls.