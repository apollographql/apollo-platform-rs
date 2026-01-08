//! Tests for trace/span isolation.

use apollo_opentelemetry_test::{TelemetryContext, assert_span};
use opentelemetry::KeyValue;
use opentelemetry::trace::{Tracer, TracerProvider};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Helper to create spans using the global tracer provider.
fn create_span(name: &'static str) {
    let provider = opentelemetry::global::tracer_provider();
    let tracer = provider.tracer("test");
    tracer.in_span(name, |_cx| {});
}

/// Helper to create spans with attributes.
fn create_span_with_attrs(name: &'static str, attrs: &[KeyValue]) {
    use opentelemetry::trace::SpanKind;
    let provider = opentelemetry::global::tracer_provider();
    let tracer = provider.tracer("test");
    let mut builder = tracer.span_builder(name);
    builder.span_kind = Some(SpanKind::Server);
    builder.attributes = Some(attrs.to_vec());
    let _span = builder.start(&tracer);
}

#[test]
fn test_sync_trace_capture() {
    let ctx = TelemetryContext::new();

    create_span("sync-span-1");
    create_span("sync-span-2");

    assert_span!(ctx, "sync-span-1");
    assert_span!(ctx, "sync-span-2");
}

#[tokio::test]
async fn test_async_trace_capture() {
    let ctx = TelemetryContext::new();

    create_span("async-span-1");
    create_span("async-span-2");

    assert_span!(ctx, "async-span-1");
    assert_span!(ctx, "async-span-2");
}

#[test]
fn test_concurrent_trace_isolation() {
    use std::thread;

    let success_count = Arc::new(AtomicUsize::new(0));
    let handles: Vec<_> = (0..10)
        .map(|i| {
            let success_count = Arc::clone(&success_count);
            thread::spawn(move || {
                let ctx = TelemetryContext::new();

                let span_name = Box::leak(format!("thread-{i}-span").into_boxed_str());
                create_span(span_name);

                let spans = ctx.spans();
                if spans.len() == 1 && spans[0].name == *span_name {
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_concurrent_async_isolation_within_runtime() {
    let ctx = TelemetryContext::new();

    for i in 0..5 {
        let span_name = Box::leak(format!("multi-thread-span-{i}").into_boxed_str());
        create_span(span_name);
    }

    assert_eq!(ctx.spans().len(), 5);
}

#[test]
fn test_context_cleanup_on_drop() {
    {
        let ctx = TelemetryContext::new();
        create_span("before-drop");
        assert_eq!(ctx.spans().len(), 1);
    }

    let ctx = TelemetryContext::new();
    create_span("after-drop");

    assert_span!(ctx, "after-drop");
    assert_eq!(ctx.spans().len(), 1);
}

#[test]
fn test_span_with_attributes() {
    use opentelemetry::trace::SpanKind;

    let ctx = TelemetryContext::new();

    create_span_with_attrs(
        "http-request",
        &[
            KeyValue::new("http.method", "GET"),
            KeyValue::new("http.url", "/api/users"),
        ],
    );

    assert_span!(ctx, "http-request");
    assert_span!(ctx, "http-request", "http.method" => "GET");
    assert_span!(ctx, "http-request", "http.url" => "/api/users");
    assert_span!(ctx, "http-request", "http.method" => "GET", "http.url" => "/api/users");
    assert_span!(ctx, "http-request", kind = SpanKind::Server);
    assert_span!(ctx, "http-request", kind = SpanKind::Server, "http.method" => "GET");
}
