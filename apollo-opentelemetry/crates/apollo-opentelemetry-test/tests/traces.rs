//! Tests for trace capture and assertion macros.

use apollo_opentelemetry_test::{TelemetryContext, assert_span, assert_spans_snapshot};
use opentelemetry::KeyValue;
use opentelemetry::trace::{Span, SpanKind, Status, Tracer, TracerProvider};

fn create_span(name: &'static str) {
    let provider = opentelemetry::global::tracer_provider();
    let tracer = provider.tracer("test");
    tracer.in_span(name, |_cx| {});
}

fn create_span_with_kind_and_attrs(name: &'static str, kind: SpanKind, attrs: &[KeyValue]) {
    let provider = opentelemetry::global::tracer_provider();
    let tracer = provider.tracer("test");
    let mut builder = tracer.span_builder(name);
    builder.span_kind = Some(kind);
    builder.attributes = Some(attrs.to_vec());
    let _span = builder.start(&tracer);
}

fn create_span_with_events(name: &'static str, events: &[(&'static str, &[KeyValue])]) {
    let provider = opentelemetry::global::tracer_provider();
    let tracer = provider.tracer("test");
    let mut span = tracer.start(name);
    for (event_name, attrs) in events {
        span.add_event(*event_name, attrs.to_vec());
    }
}

// --- Basic capture tests ---

#[test]
fn test_capture_no_async_runtime() {
    let ctx = TelemetryContext::new();
    create_span("test-span");
    assert_eq!(ctx.spans().len(), 1);
}

#[tokio::test]
async fn test_capture_tokio_runtime() {
    let ctx = TelemetryContext::new();
    create_span("test-span");
    assert_eq!(ctx.spans().len(), 1);
}

#[tokio::test]
async fn test_spans_call_is_side_effect_free() {
    let ctx = TelemetryContext::new();
    create_span("test-span");

    // We had an issue where calling `ctx.metrics()` caused a clone of each metric to be added.
    // This test just proves that it was a metrics-specific problem!
    assert_eq!(ctx.spans().len(), 1);
    assert_eq!(ctx.spans().len(), 1);
    assert_eq!(ctx.spans().len(), 1);
}

// --- assert_span! tests ---

#[test]
fn test_assert_span_by_name() {
    let ctx = TelemetryContext::new();
    create_span("my-span");
    assert_span!(ctx, "my-span");
}

#[test]
fn test_assert_span_by_kind() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs("server-span", SpanKind::Server, &[]);
    assert_span!(ctx, "server-span", kind = SpanKind::Server);
}

#[test]
fn test_assert_span_by_status() {
    let ctx = TelemetryContext::new();
    let tracer = opentelemetry::global::tracer_provider().tracer("test");

    {
        let _unset_span = tracer.span_builder("example").start(&tracer);
    }

    {
        let mut ok_span = tracer.span_builder("example").start(&tracer);
        ok_span.set_status(Status::Ok);
    }

    {
        let mut err_span = tracer.span_builder("example").start(&tracer);
        err_span.set_status(Status::error("something went wrong"));
    }

    assert_span!(ctx, "example", status = Status::Unset);
    assert_span!(ctx, "example", status = Status::Ok);
    assert_span!(ctx, "example", status = Status::Error { description } if description == "something went wrong");
}

#[test]
#[should_panic(expected = r#"span "example" found but has the wrong status"#)]
fn test_assert_span_by_wrong_status() {
    let ctx = TelemetryContext::new();
    let tracer = opentelemetry::global::tracer_provider().tracer("test");

    {
        let _unset_span = tracer.span_builder("example").start(&tracer);
    }

    assert_span!(ctx, "example", status = Status::Ok);
}

#[test]
#[should_panic(expected = r#"span "example" found but has the wrong status"#)]
fn test_assert_span_by_status_wrong_description() {
    let ctx = TelemetryContext::new();
    let tracer = opentelemetry::global::tracer_provider().tracer("test");

    {
        let mut err_span = tracer.span_builder("example").start(&tracer);
        err_span.set_status(Status::error("something went wrong"));
    }

    assert_span!(ctx, "example", status = Status::Error { description } if description == "something went right");
}

#[test]
fn test_assert_span_by_attributes() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("http.method", "GET")],
    );
    assert_span!(ctx, "http-span", "http.method" = "GET");
}

#[test]
fn test_assert_multiple_spans_by_attributes() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("http.method", "GET")],
    );
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("http.method", "POST")],
    );
    assert_span!(ctx, "http-span", "http.method" = "GET");
    assert_span!(ctx, "http-span", "http.method" = "POST");
}

#[test]
fn test_assert_span_attribute_absent() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("http.method", "GET")],
    );
    assert_span!(ctx, "http-span", "http.method" = "GET", !"server.port");
}

#[test]
#[should_panic(expected = "server.port: expected absent, got I64(8080)")]
fn test_assert_span_attribute_absent_fails_when_present() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("server.port", 8080i64)],
    );
    assert_span!(ctx, "http-span", !"server.port");
}

#[test]
fn test_assert_span_combining_assertions() {
    let ctx = TelemetryContext::new();
    let tracer = opentelemetry::global::tracer_provider().tracer("test");

    {
        let mut err_span = tracer
            .span_builder("example")
            .with_kind(SpanKind::Client)
            .with_attributes([KeyValue::new("attr", 1)])
            .start(&tracer);
        err_span.set_status(Status::error("something went wrong"));
    }

    assert_span!(
        ctx,
        "example",
        kind = SpanKind::Client,
        status = Status::Error { .. },
        "attr" = 1
    );
    assert_span!(ctx,
        "example",
        status = Status::Error { description } if description == "something went wrong",
        kind = SpanKind::Client,
        "attr" = 1,
    );
}

#[test]
#[should_panic(expected = r#"http.method: expected String with value "GET", got String("POST")"#)]
fn test_assert_span_missing_attributes() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Client,
        &[KeyValue::new("http.method", "POST")],
    );
    assert_span!(
        ctx,
        "http-span",
        kind = SpanKind::Client,
        "http.method" = "GET"
    );
}

#[test]
#[should_panic(expected = r#"span "http-span" found but has the wrong kind"#)]
fn test_assert_span_wrong_kind() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "http-span",
        SpanKind::Server,
        &[KeyValue::new("http.method", "POST")],
    );
    assert_span!(
        ctx,
        "http-span",
        kind = SpanKind::Client,
        "http.method" = "POST"
    );
}

// --- Span event tests ---

#[test]
fn test_span_with_events() {
    let ctx = TelemetryContext::new();
    create_span_with_events(
        "span-with-events",
        &[
            ("event-1", &[]),
            ("event-2", &[KeyValue::new("key", "value")]),
        ],
    );
    let spans = ctx.spans();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].events.len(), 2);
    assert_eq!(spans[0].events[0].name, "event-1");
    assert_eq!(spans[0].events[1].name, "event-2");
    assert_eq!(spans[0].events[1].attributes.len(), 1);
    assert_eq!(spans[0].events[1].attributes[0].key.as_str(), "key");
    assert_eq!(spans[0].events[1].attributes[0].value.to_string(), "value");
}

#[test]
fn test_span_events_snapshot() {
    let ctx = TelemetryContext::new();
    create_span_with_events(
        "events-span",
        &[(
            "exception",
            &[KeyValue::new("exception.type", "RuntimeError")],
        )],
    );
    assert_spans_snapshot!(ctx, @r#"
    - name: events-span
      span_kind: Internal
      is_sampled: true
      events:
        - name: exception
          attributes:
            exception.type: RuntimeError
    "#);
}

// --- Snapshot tests ---

#[test]
fn test_snapshot() {
    let ctx = TelemetryContext::new();
    create_span("snapshot-span");
    assert_spans_snapshot!(ctx);
}

#[test]
fn test_snapshot_inline() {
    let ctx = TelemetryContext::new();
    create_span("inline-span");
    assert_spans_snapshot!(ctx, @r#"
    - name: inline-span
      span_kind: Internal
      is_sampled: true
    "#);
}

// --- Type mismatch error message tests ---

#[test]
#[should_panic(expected = "expected String with value \"42\", got I64(42)")]
fn test_span_type_mismatch_string_vs_int() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "typed-span",
        SpanKind::Internal,
        &[KeyValue::new("count", 42i64)],
    );
    // This should fail with a helpful error showing type mismatch
    assert_span!(ctx, "typed-span", "count" = "42");
}

#[test]
#[should_panic(expected = "expected I64 with value 42, got String(\"42\")")]
fn test_span_type_mismatch_int_vs_string() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "typed-span",
        SpanKind::Internal,
        &[KeyValue::new("count", "42")],
    );
    // This should fail with a helpful error showing type mismatch
    assert_span!(ctx, "typed-span", "count" = 42i64);
}

#[test]
#[should_panic(expected = "expected Bool with value true, got String(\"true\")")]
fn test_span_type_mismatch_bool_vs_string() {
    let ctx = TelemetryContext::new();
    create_span_with_kind_and_attrs(
        "typed-span",
        SpanKind::Internal,
        &[KeyValue::new("enabled", "true")],
    );
    assert_span!(ctx, "typed-span", "enabled" = true);
}

// --- Isolation tests ---

#[test]
fn test_isolation_sync() {
    use std::thread;

    let handles: Vec<_> = (0..10)
        .map(|_| {
            thread::spawn(|| {
                let ctx = TelemetryContext::new();
                create_span("isolated-span");
                assert_eq!(ctx.spans().len(), 1);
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
        create_span("before-drop");
        assert_eq!(ctx.spans().len(), 1);
    }

    let ctx = TelemetryContext::new();
    create_span("after-drop");
    assert_eq!(ctx.spans().len(), 1);
    assert_span!(ctx, "after-drop");
}

#[tokio::test]
async fn test_spawned_tasks_share_context() {
    let ctx = TelemetryContext::new();

    // Spawn a task that creates a span
    tokio::spawn(async {
        create_span("spawned-span");
    })
    .await
    .unwrap();

    // The span from the spawned task should be captured in the parent context
    assert_eq!(ctx.spans().len(), 1);
    assert_span!(ctx, "spawned-span");
}
