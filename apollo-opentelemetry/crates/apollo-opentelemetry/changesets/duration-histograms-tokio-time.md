---
type: feat!
description: duration histograms and the export rate limiter read Tokio time; metrics::Clock and the with_clock APIs are removed
---

`RecordDurationGuard` and `HistogramExt::record_duration_on_drop` now measure elapsed time with
`tokio::time::Instant`, and so does the rate limiter that caps exported logs and spans. In a test,
`tokio::time::pause` and `tokio::time::advance` control the durations these record. Outside a Tokio
runtime they read the system's monotonic clock.

A telemetry pipeline built from configuration has one export rate limiter, shared by every thread
that emits through it. If a test pauses and advances Tokio time and emits through that pipeline,
logs and spans emitted on threads that read the real clock can be dropped until real time catches
up. Tests that capture telemetry with `apollo-opentelemetry-test`'s `TelemetryContext` don't go
through the export rate limiter and aren't affected.

**Migration:** `apollo_opentelemetry::metrics::Clock`, `RecordDurationGuard::with_clock` and
`HistogramExt::record_duration_on_drop_with_clock` are removed. Use `RecordDurationGuard::new` or
`record_duration_on_drop`, and in tests replace `Clock::mock()` and `Mock::increment` with a
`#[tokio::test(start_paused = true)]` test and `tokio::time::advance`. Both need Tokio's
`test-util` feature in your dev-dependencies:

```rust
#[tokio::test(start_paused = true)]
async fn records_the_elapsed_time() {
    let _guard = histogram.record_duration_on_drop([]);
    tokio::time::advance(Duration::from_millis(500)).await;
    // the guard records 0.5 s when dropped
}
```

A test whose code waits on real I/O, such as a socket, can't pause time: Tokio would skip ahead to
the next timer while the I/O is pending. Hide the recorded values in its metric snapshots with
`apollo-opentelemetry-test`'s `TelemetryContextBuilder::redact_values` instead.
