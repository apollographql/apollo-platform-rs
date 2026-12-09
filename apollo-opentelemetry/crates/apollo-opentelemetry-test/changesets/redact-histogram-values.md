---
type: feat
description: hide a histogram's recorded values in metric snapshots with TelemetryContextBuilder::redact_values
---

`TelemetryContext::builder().redact_values("http.client.request.duration")` makes
`assert_metrics_snapshot!` show `"[redacted]"` for that histogram's `sum`, `min`, `max` and
`bucket_counts`, while still showing its `count`, bounds and attributes. Use it for a histogram
whose values depend on wall-clock time, such as a request duration in a test that talks over a
real socket.
