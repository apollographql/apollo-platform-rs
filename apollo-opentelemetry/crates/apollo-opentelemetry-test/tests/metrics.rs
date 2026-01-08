//! Tests for metric capture and assertion macros.

use apollo_opentelemetry_test::{
    TelemetryContext, assert_metric, assert_metrics_snapshot, assert_metrics_snapshot_inline,
};
use opentelemetry::KeyValue;

fn record_counter(name: &'static str, value: u64, attrs: &[KeyValue]) {
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let counter = meter.u64_counter(name).build();
    counter.add(value, attrs);
}

// --- Basic capture tests ---

#[test]
fn test_capture_sync() {
    let ctx = TelemetryContext::new();
    record_counter("test-counter", 1, &[]);
    assert_eq!(ctx.metrics().len(), 1);
}

#[tokio::test]
async fn test_capture_async() {
    let ctx = TelemetryContext::new();
    record_counter("test-counter", 1, &[]);
    assert_eq!(ctx.metrics().len(), 1);
}

// --- assert_metric! tests ---

#[test]
fn test_assert_metric_by_name() {
    let ctx = TelemetryContext::new();
    record_counter("my-counter", 1, &[]);
    assert_metric!(ctx, "my-counter");
}

#[test]
fn test_assert_metric_by_attributes() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    assert_metric!(ctx, "http-requests", "method" => "GET");
}

#[test]
fn test_assert_metric_multiple_attribute_values() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    record_counter("http-requests", 2, &[KeyValue::new("method", "POST")]);
    assert_metric!(ctx, "http-requests", "method" => "GET");
    assert_metric!(ctx, "http-requests", "method" => "POST");
}

// --- Type mismatch error message tests ---

#[test]
#[should_panic(expected = "expected String with value \"42\", got I64(42)")]
fn test_metric_type_mismatch_string_vs_int() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", 42i64)]);
    // This should fail - string "42" doesn't match integer 42
    assert_metric!(ctx, "typed-metric", "count" => "42");
}

#[test]
#[should_panic(expected = "expected I64 with value 42, got String(\"42\")")]
fn test_metric_type_mismatch_int_vs_string() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", "42")]);
    // This should fail - integer 42 doesn't match string "42"
    assert_metric!(ctx, "typed-metric", "count" => 42i64);
}

#[test]
fn test_metric_type_safe_int_match() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", 42i64)]);
    // This should pass - integer matches integer
    assert_metric!(ctx, "typed-metric", "count" => 42i64);
}

// --- Snapshot tests ---

#[test]
fn test_snapshot() {
    let ctx = TelemetryContext::new();
    record_counter("snapshot-counter", 42, &[]);
    assert_metrics_snapshot!(ctx);
}

#[test]
fn test_snapshot_inline() {
    let ctx = TelemetryContext::new();
    record_counter("inline-counter", 1, &[]);
    assert_metrics_snapshot_inline!(ctx, @r#"
    - name: inline-counter
      data:
        type: Sum
        data_points:
          - value: 1
        is_monotonic: true
        temporality: Cumulative
    "#);
}

// --- Isolation tests ---

#[test]
fn test_isolation_sync() {
    use std::thread;

    let handles: Vec<_> = (0..10)
        .map(|_| {
            thread::spawn(|| {
                let ctx = TelemetryContext::new();
                record_counter("isolated-counter", 1, &[]);
                assert_eq!(ctx.metrics().len(), 1);
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("thread panicked");
    }
}

#[test]
fn test_isolation_cleanup_on_drop() {
    {
        let ctx = TelemetryContext::new();
        record_counter("before-drop", 1, &[]);
        assert_eq!(ctx.metrics().len(), 1);
    }

    let ctx = TelemetryContext::new();
    record_counter("after-drop", 1, &[]);
    assert_eq!(ctx.metrics().len(), 1);
    assert_metric!(ctx, "after-drop");
}

#[tokio::test]
async fn test_spawned_tasks_share_context() {
    let ctx = TelemetryContext::new();

    tokio::spawn(async {
        record_counter("spawned-metric", 1, &[]);
    })
    .await
    .unwrap();

    assert_eq!(ctx.metrics().len(), 1);
    assert_metric!(ctx, "spawned-metric");
}
