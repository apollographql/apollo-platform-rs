---
type: feat
description: assert an attribute is absent in `assert_metric!`, `assert_span!`, and `assert_log!`
---

The assertion macros gain support for asserting that a named attribute is
absent from the matched data point, span, or log record. Use the `!"key"`
shorthand inside `assert_metric!`, or pass the new `Absent` matcher
in any assertion macro:

```rust
use apollo_opentelemetry_test::{TelemetryContext, assert_metric, Absent};

let ctx = TelemetryContext::new();
// ...record a metric with `server.address` but no `server.port`...

// Shorthand — `assert_metric!` only:
assert_metric!(
    ctx,
    "http.client.request.duration",
    "server.address" = "/var/run/app.sock",
    !"server.port",
);

// Longhand — works in any assertion macro:
assert_metric!(ctx, "http.client.request.duration", "server.port" = Absent);
```

Presence and absence matchers compose in a single call: every `=` attribute
must match and every `!` attribute must be missing on the same data point.
