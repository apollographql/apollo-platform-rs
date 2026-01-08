//! Tests for metrics isolation.

use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
use opentelemetry::KeyValue;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Helper to create a counter using the global meter provider.
fn increment_counter(name: &'static str, value: u64, attributes: &[KeyValue]) {
    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");
    let counter = meter.u64_counter(name).build();
    counter.add(value, attributes);
}

#[test]
fn test_sync_metric_capture() {
    let ctx = TelemetryContext::new();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");

    let counter = meter.u64_counter("requests").build();
    counter.add(1, &[]);
    counter.add(2, &[]);

    assert_metric!(ctx, "requests");
}

#[tokio::test]
async fn test_async_metric_capture() {
    let ctx = TelemetryContext::new();

    increment_counter("test.async_counter", 5, &[]);

    assert_metric!(ctx, "test.async_counter");
}

#[test]
fn test_concurrent_metric_isolation() {
    use std::thread;

    let success_count = Arc::new(AtomicUsize::new(0));
    let handles: Vec<_> = (0..10)
        .map(|i| {
            let success_count = Arc::clone(&success_count);
            thread::spawn(move || {
                let ctx = TelemetryContext::new();

                let counter_name: &'static str =
                    Box::leak(format!("test.thread_{}_counter", i).into_boxed_str());
                increment_counter(counter_name, 1, &[]);

                let metrics = ctx.metrics();
                if metrics.len() == 1 && metrics[0].name == counter_name {
                    success_count.fetch_add(1, Ordering::SeqCst);
                }
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("thread panicked");
    }

    assert_eq!(success_count.load(Ordering::SeqCst), 10);
}

#[test]
fn test_metric_with_attributes() {
    let ctx = TelemetryContext::new();

    increment_counter("test.http_requests", 1, &[KeyValue::new("method", "GET")]);
    increment_counter("test.http_requests", 2, &[KeyValue::new("method", "POST")]);

    assert_metric!(ctx, "test.http_requests");
    assert_metric!(ctx, "test.http_requests", "method" => "GET");
    assert_metric!(ctx, "test.http_requests", "method" => "POST");
}

#[test]
fn test_multiple_metric_types() {
    let ctx = TelemetryContext::new();

    let provider = opentelemetry::global::meter_provider();
    let meter = provider.meter("test");

    let counter = meter.u64_counter("test.counter").build();
    counter.add(10, &[]);

    let histogram = meter.f64_histogram("test.histogram").build();
    histogram.record(1.5, &[]);
    histogram.record(2.5, &[]);

    assert_metric!(ctx, "test.counter");
    assert_metric!(ctx, "test.histogram");
}
