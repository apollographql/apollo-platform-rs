---
type: feat
description: support asserting metric values in `assert_metric!`
---

Adds an optional parameter to `assert_metric!` that asserts the value of
the metric if one is found that has the expected attributes.

```rust
// For counters and gauges...
assert_metric!(cx, "power", value: 9000);
assert_metric!(cx,
    "http.server.active_requests",
    value: 123,
    "http.request.method" = "GET",
);
```

Histograms don't have a single value, so you have to specify if you want
to assert the number of measurements (`count`) or the sum of the measurements
(`sum`):

```rust
assert_metric!(cx, "my.app.histogram", count: 6 /*, optional attrs */);
assert_metric!(cx, "my.app.histogram", sum: 7);
```
