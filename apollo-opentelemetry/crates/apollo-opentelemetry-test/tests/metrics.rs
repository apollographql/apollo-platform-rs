//! Tests for metric capture and assertion macros.

use apollo_opentelemetry_test::{Absent, TelemetryContext, assert_metric, assert_metrics_snapshot};
use opentelemetry::KeyValue;

fn record_counter(name: &'static str, value: u64, attrs: &[KeyValue]) {
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let counter = meter.u64_counter(name).build();
    counter.add(value, attrs);
}

// --- Basic capture tests ---

#[test]
fn test_capture_no_async_runtime() {
    let ctx = TelemetryContext::new();
    record_counter("test-counter", 1, &[]);
    assert_eq!(ctx.metrics().len(), 1);
}

#[tokio::test]
async fn test_capture_tokio_runtime() {
    let ctx = TelemetryContext::new();
    record_counter("test-counter", 1, &[]);
    assert_eq!(ctx.metrics().len(), 1);
}

#[tokio::test]
async fn test_metrics_call_is_side_effect_free() {
    let ctx = TelemetryContext::new();
    record_counter("test-counter", 1, &[]);

    // We had an issue where calling `ctx.metrics()` caused a clone of each metric to be added:
    // https://github.com/apollographql/apollo-platform-rs/pull/297
    // This especially interfered with cases where `assert_metrics_snapshot!` was used together
    // with other metrics assertions.
    assert_eq!(ctx.metrics().len(), 1);
    assert_eq!(ctx.metrics().len(), 1);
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
fn test_assert_metric_value() {
    let ctx = TelemetryContext::new();
    record_counter("my-counter", 1, &[]);
    assert_metric!(ctx, "my-counter", value: 1);
}

#[test]
#[should_panic(
    expected = "metric \"my-counter\" found but value mismatch:\n  expected value 2, got I64(1)"
)]
fn test_assert_metric_wrong_value() {
    let ctx = TelemetryContext::new();
    record_counter("my-counter", 1, &[]);
    assert_metric!(ctx, "my-counter", value: 2);
}

#[test]
fn test_assert_metric_by_attributes() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    assert_metric!(ctx, "http-requests", "method" = "GET");
}

// --- Absent attribute matcher ---

/// `!"key"` shorthand passes when the named attribute is not on the data point.
#[test]
fn test_assert_metric_attribute_absent_shorthand() {
    let ctx = TelemetryContext::new();
    record_counter(
        "http-requests",
        1,
        &[KeyValue::new("server.address", "/var/run/app.sock")],
    );
    assert_metric!(
        ctx,
        "http-requests",
        "server.address" = "/var/run/app.sock",
        !"server.port"
    );
}

/// `= Absent` longhand is equivalent to the `!"key"` shorthand and works in any
/// position the macro accepts an attribute matcher.
#[test]
fn test_assert_metric_attribute_absent_explicit() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[]);
    assert_metric!(ctx, "http-requests", "server.port" = Absent);
}

/// An absence assertion fails when the attribute is in fact present on the
/// matched data point.
#[test]
#[should_panic(expected = "server.port: expected absent, got I64(8080)")]
fn test_assert_metric_attribute_absent_fails_when_present() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("server.port", 8080i64)]);
    assert_metric!(ctx, "http-requests", !"server.port");
}

/// Absence and presence matchers compose in a single call — every `=` attribute
/// must match and every `!` attribute must be absent on the same data point.
#[test]
fn test_assert_metric_mixed_presence_and_absence() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    assert_metric!(
        ctx,
        "http-requests",
        "method" = "GET",
        !"server.port",
        !"network.protocol.version"
    );
}

/// Absence assertions also compose with the value matcher.
#[test]
fn test_assert_metric_value_with_absence() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 5, &[KeyValue::new("method", "GET")]);
    assert_metric!(
        ctx,
        "http-requests",
        value: 5,
        "method" = "GET",
        !"server.port"
    );
}

#[test]
fn test_assert_metric_multiple_attribute_values() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    record_counter("http-requests", 2, &[KeyValue::new("method", "POST")]);
    assert_metric!(ctx, "http-requests", value: 1, "method" = "GET");
    assert_metric!(ctx, "http-requests", value: 2, "method" = "POST");
}

#[test]
fn test_assert_metric_histogram_count() {
    let ctx = TelemetryContext::new();
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let histogram = meter.u64_histogram("inline-histogram").build();
    histogram.record(1, &[]);
    histogram.record(2, &[]);

    assert_metric!(ctx, "inline-histogram", count: 2);
}

#[test]
fn test_assert_metric_histogram_sum() {
    let ctx = TelemetryContext::new();
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let histogram = meter.u64_histogram("inline-histogram").build();
    histogram.record(1, &[]);
    histogram.record(2, &[]);

    assert_metric!(ctx, "inline-histogram", sum: 3i64);
}

#[test]
fn test_assert_metric_gauge_float() {
    let ctx = TelemetryContext::new();
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let gauge = meter.f64_gauge("gauging").build();
    gauge.record(12.34, &[]);

    assert_metric!(ctx, "gauging", value: 12.34);
}

// --- Type mismatch error message tests ---

#[test]
#[should_panic(expected = "expected String with value \"42\", got I64(42)")]
fn test_metric_type_mismatch_string_vs_int() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", 42i64)]);
    // This should fail - string "42" doesn't match integer 42
    assert_metric!(ctx, "typed-metric", "count" = "42");
}

#[test]
#[should_panic(expected = "expected I64 with value 42, got String(\"42\")")]
fn test_metric_type_mismatch_int_vs_string() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", "42")]);
    // This should fail - integer 42 doesn't match string "42"
    assert_metric!(ctx, "typed-metric", "count" = 42i64);
}

#[test]
fn test_metric_type_safe_int_match() {
    let ctx = TelemetryContext::new();
    record_counter("typed-metric", 1, &[KeyValue::new("count", 42i64)]);
    // This should pass - integer matches integer
    assert_metric!(ctx, "typed-metric", "count" = 42i64);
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
    assert_metrics_snapshot!(ctx, @r#"
    - name: inline-counter
      data:
        type: Sum
        data_points:
          - value: 1
        is_monotonic: true
        temporality: Cumulative
    "#);
}

#[test]
fn test_snapshot_gauge() {
    let ctx = TelemetryContext::new();
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let gauge = meter.u64_gauge("inline-gauge").build();
    gauge.record(1, &[]);
    assert_metrics_snapshot!(ctx, @r"
    - name: inline-gauge
      data:
        type: Gauge
        data_points:
          - value: 1
    ");
}

#[test]
fn test_snapshot_histogram() {
    let ctx = TelemetryContext::new();
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let histogram = meter.u64_histogram("inline-histogram").build();
    histogram.record(1, &[]);
    histogram.record(2, &[]);
    histogram.record(20, &[]);
    histogram.record(3, &[]);
    assert_metrics_snapshot!(ctx, @r"
    - name: inline-histogram
      data:
        type: Histogram
        data_points:
          - count: 4
            sum: 26
            min: 1
            max: 20
            bounds:
              - 0
              - 5
              - 10
              - 25
              - 50
              - 75
              - 100
              - 250
              - 500
              - 750
              - 1000
              - 2500
              - 5000
              - 7500
              - 10000
            bucket_counts:
              - 0
              - 3
              - 0
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    ");
}

#[test]
fn test_snapshot_multiple_attribute_values_deterministic() {
    let ctx = TelemetryContext::new();
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    record_counter("http-requests", 2, &[KeyValue::new("method", "POST")]);
    assert_metrics_snapshot!(ctx, @r"
    - name: http-requests
      data:
        type: Sum
        data_points:
          - attributes:
              method: GET
            value: 1
          - attributes:
              method: POST
            value: 2
        is_monotonic: true
        temporality: Cumulative
    ");

    // Create a new context, record metrics in a different order, and check that the snapshot is
    // the same
    drop(ctx);
    let ctx = TelemetryContext::new();

    record_counter("http-requests", 2, &[KeyValue::new("method", "POST")]);
    record_counter("http-requests", 1, &[KeyValue::new("method", "GET")]);
    assert_metrics_snapshot!(ctx, @r"
    - name: http-requests
      data:
        type: Sum
        data_points:
          - attributes:
              method: GET
            value: 1
          - attributes:
              method: POST
            value: 2
        is_monotonic: true
        temporality: Cumulative
    ");
}

#[test]
fn test_snapshot_different_metrics_deterministic() {
    let ctx = TelemetryContext::new();
    record_counter("get-request", 1, &[]);
    record_counter("post-request", 2, &[]);
    assert_metrics_snapshot!(ctx, @r"
    - name: get-request
      data:
        type: Sum
        data_points:
          - value: 1
        is_monotonic: true
        temporality: Cumulative
    - name: post-request
      data:
        type: Sum
        data_points:
          - value: 2
        is_monotonic: true
        temporality: Cumulative
    ");

    // Create a new context, record metrics in a different order, and check that the snapshot is
    // the same
    drop(ctx);
    let ctx = TelemetryContext::new();

    record_counter("post-requests", 2, &[]);
    record_counter("get-request", 1, &[]);
    assert_metrics_snapshot!(ctx, @r"
    - name: get-request
      data:
        type: Sum
        data_points:
          - value: 1
        is_monotonic: true
        temporality: Cumulative
    - name: post-requests
      data:
        type: Sum
        data_points:
          - value: 2
        is_monotonic: true
        temporality: Cumulative
    ");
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

// --- Builder with views tests ---

use opentelemetry_sdk::metrics::{Aggregation, Instrument, StreamBuilder};

fn find_metric<'a>(
    metrics: &'a [opentelemetry_sdk::metrics::data::ResourceMetrics],
    name: &str,
) -> Option<&'a opentelemetry_sdk::metrics::data::Metric> {
    metrics
        .iter()
        .flat_map(|rm| rm.scope_metrics())
        .flat_map(|sm| sm.metrics())
        .find(|m| m.name() == name)
}

#[test]
fn test_builder_with_view_renames_metric() {
    let ctx = TelemetryContext::builder()
        .with_view(|instrument: &Instrument| {
            if instrument.name() == "original.counter" {
                Some(
                    StreamBuilder::default()
                        .with_name("renamed.counter")
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .build();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let counter = meter.u64_counter("original.counter").build();
    counter.add(1, &[]);

    let metrics = ctx.metrics();
    assert!(find_metric(&metrics, "renamed.counter").is_some());
    assert!(find_metric(&metrics, "original.counter").is_none());
}

#[test]
fn test_builder_with_view_drops_metric() {
    let ctx = TelemetryContext::builder()
        .with_view(|instrument: &Instrument| {
            if instrument.name() == "noisy.metric" {
                Some(
                    StreamBuilder::default()
                        .with_aggregation(Aggregation::Drop)
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .build();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");

    let noisy = meter.u64_counter("noisy.metric").build();
    noisy.add(100, &[]);

    let important = meter.u64_counter("important.metric").build();
    important.add(1, &[]);

    let metrics = ctx.metrics();
    assert!(find_metric(&metrics, "noisy.metric").is_none());
    assert!(find_metric(&metrics, "important.metric").is_some());
}

#[test]
fn test_builder_with_multiple_views() {
    let ctx = TelemetryContext::builder()
        .with_view(|instrument: &Instrument| {
            if instrument.name().starts_with("http.") {
                Some(
                    StreamBuilder::default()
                        .with_description("HTTP metric")
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .with_view(|instrument: &Instrument| {
            if instrument.name().starts_with("db.") {
                Some(
                    StreamBuilder::default()
                        .with_description("Database metric")
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .build();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");

    let http = meter.u64_counter("http.requests").build();
    http.add(1, &[]);

    let db = meter.u64_counter("db.queries").build();
    db.add(1, &[]);

    let metrics = ctx.metrics();

    let http_metric = find_metric(&metrics, "http.requests").expect("http.requests not found");
    assert_eq!(http_metric.description(), "HTTP metric");

    let db_metric = find_metric(&metrics, "db.queries").expect("db.queries not found");
    assert_eq!(db_metric.description(), "Database metric");
}

#[test]
fn test_builder_with_view_and_stdout() {
    // Just verify the builder works with both view and stdout
    let ctx = TelemetryContext::builder()
        .with_view(|_: &Instrument| None)
        .with_stdout()
        .build();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let counter = meter.u64_counter("test.counter").build();
    counter.add(1, &[]);

    assert_eq!(ctx.metrics().len(), 1);
}
