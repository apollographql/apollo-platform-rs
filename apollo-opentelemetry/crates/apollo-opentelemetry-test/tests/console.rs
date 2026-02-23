//! Integration tests for stdout output capture and verification.

use apollo_opentelemetry_test::{OutputBuffer, TelemetryContext};
use log::{error, info, warn};
use opentelemetry::KeyValue;
use opentelemetry::trace::{Span, SpanKind, Tracer, TracerProvider};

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

// --- Log output tests ---

#[test]
fn test_log_output_format() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    info!("test message");

    let output = buffer.to_string();
    // Format: HH:MM:SS.mmm [LEVEL] target, message
    assert!(output.contains("[INFO]"), "should contain INFO level tag");
    assert!(output.contains("test message"), "should contain message");
    assert!(
        output.contains("console"),
        "should contain target (test module)"
    );
}

#[test]
fn test_log_output_with_attributes() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    info!(request_id = "abc123"; "processing request");

    let output = buffer.to_string();
    assert!(output.contains("[INFO]"));
    assert!(output.contains("processing request"));
    assert!(output.contains("request_id=abc123"));
}

#[test]
fn test_log_output_multiple_levels() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    info!("info message");
    warn!("warn message");
    error!("error message");

    let output = buffer.to_string();

    // Each log should be on its own line
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 3);

    assert!(lines[0].contains("[INFO]"));
    assert!(lines[0].contains("info message"));

    assert!(lines[1].contains("[WARN]"));
    assert!(lines[1].contains("warn message"));

    assert!(lines[2].contains("[ERROR]"));
    assert!(lines[2].contains("error message"));
}

#[test]
fn test_log_output_time_format() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    info!("timed message");

    let output = buffer.to_string();
    // Time format should be HH:MM:SS.mmm
    let time_pattern = regex::Regex::new(r"\d{2}:\d{2}:\d{2}\.\d{3}").unwrap();
    assert!(
        time_pattern.is_match(&output),
        "output should contain time in HH:MM:SS.mmm format: {output}"
    );
}

// --- Span output tests ---

#[test]
fn test_span_output_format() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    create_span("test-span");

    let output = buffer.to_string();
    // Format: HH:MM:SS.mmm [STATUS] scope, name, kind, duration
    assert!(output.contains("[UNSET]"), "should contain UNSET status");
    assert!(output.contains("test-span"), "should contain span name");
    assert!(output.contains("Internal"), "should contain span kind");
    assert!(output.contains("test"), "should contain scope name");
}

#[test]
fn test_span_output_with_attributes() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    create_span_with_kind_and_attrs(
        "http-request",
        SpanKind::Server,
        &[
            KeyValue::new("http.method", "GET"),
            KeyValue::new("http.url", "/api/users"),
        ],
    );

    let output = buffer.to_string();
    assert!(output.contains("http-request"));
    assert!(output.contains("Server"));
    assert!(output.contains("http.method=GET"));
    assert!(output.contains("http.url=/api/users"));
}

#[test]
fn test_span_output_with_events() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    create_span_with_events(
        "span-with-events",
        &[
            ("event-one", &[]),
            ("event-two", &[KeyValue::new("detail", "value")]),
        ],
    );

    let output = buffer.to_string();
    let lines: Vec<&str> = output.lines().collect();

    // First line is the span itself
    assert!(lines[0].contains("span-with-events"));

    // Events are indented with bullet points
    assert!(lines[1].contains("•"));
    assert!(lines[1].contains("event-one"));

    assert!(lines[2].contains("•"));
    assert!(lines[2].contains("event-two"));
    assert!(lines[2].contains("detail=value"));
}

#[test]
fn test_span_output_duration_format() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();
    create_span("quick-span");

    let output = buffer.to_string();
    // Duration should be formatted as µs, ms, or s
    let duration_pattern = regex::Regex::new(r"\d+(\.\d+)?(µs|ms|s)").unwrap();
    assert!(
        duration_pattern.is_match(&output),
        "output should contain duration: {output}"
    );
}

// --- Combined output tests ---

#[test]
fn test_mixed_logs_and_spans() {
    let buffer = OutputBuffer::default();
    let _ctx = TelemetryContext::builder()
        .with_buffer(buffer.clone())
        .build();

    info!("starting operation");
    create_span("operation-span");
    info!("operation complete");

    let output = buffer.to_string();
    let lines: Vec<&str> = output.lines().collect();

    // Should have at least 3 lines (2 logs + 1 span)
    assert!(lines.len() >= 3);

    // Verify we have both logs and spans in output
    assert!(output.contains("[INFO]"));
    assert!(output.contains("[UNSET]"));
    assert!(output.contains("starting operation"));
    assert!(output.contains("operation-span"));
    assert!(output.contains("operation complete"));
}

// --- Buffer isolation tests ---

#[test]
fn test_buffer_isolation_between_tests() {
    // First context
    {
        let buffer = OutputBuffer::default();
        let _ctx = TelemetryContext::builder()
            .with_buffer(buffer.clone())
            .build();
        info!("first test message");
        let output = buffer.to_string();
        assert!(output.contains("first test message"));
        assert!(!output.contains("second test message"));
    }

    // Second context - should not see first test's output
    {
        let buffer = OutputBuffer::default();
        let _ctx = TelemetryContext::builder()
            .with_buffer(buffer.clone())
            .build();
        info!("second test message");
        let output = buffer.to_string();
        assert!(output.contains("second test message"));
        assert!(!output.contains("first test message"));
    }
}
