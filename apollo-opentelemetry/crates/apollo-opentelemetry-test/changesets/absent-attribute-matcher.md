---
type: feat
description: assert an attribute is absent with `!"key"` in `assert_metric!`, `assert_span!`, `assert_log!`, and `assert_log_contains!`
---

The assertion macros can now assert that a named attribute is absent from the
matched data point, span, or log record. Prefix the key with `!`; absence
matchers mix freely with the existing `"key" = value` presence matchers in a
single call:

```rust
use apollo_opentelemetry_test::{TelemetryContext, assert_metric};

let ctx = TelemetryContext::new();
// ...record a metric with `server.address` but no `server.port`...

assert_metric!(
    ctx,
    "http.client.request.duration",
    "server.address" = "/var/run/app.sock",
    !"server.port",
);
```

A data point matches when it carries every `=` attribute and omits every `!`
attribute. A failed absence assertion names the value it found, e.g.
`server.port: expected absent, got I64(8080)`.
