//! Pretty formatting for spans.

use opentelemetry::trace::Status;
use opentelemetry_sdk::trace::SpanData;
use owo_colors::Stream::Stdout;
use owo_colors::{OwoColorize, Style};

use super::{dimmed, format_duration, format_key_values, format_system_time, styled};
use crate::writer::SharedWriter;

pub(crate) fn print_span(writer: &SharedWriter, span: &SpanData, use_color: bool) {
    let duration = span
        .end_time
        .duration_since(span.start_time)
        .unwrap_or_default();

    let time_str = dimmed(&format_system_time(span.end_time), use_color);
    let attrs_str = format_key_values(&span.attributes, use_color);

    let (tag_text, tag_style) = match &span.status {
        Status::Unset => ("UNSET", Style::new().cyan()),
        Status::Ok => ("OK", Style::new().green()),
        Status::Error { .. } => ("ERROR", Style::new().red().bold()),
    };
    let tag = styled(&format!("[{tag_text}]"), tag_style, use_color);

    let name_str = if use_color {
        span.name
            .if_supports_color(Stdout, |s| s.bold())
            .to_string()
    } else {
        span.name.to_string()
    };

    let kind_str = format!("{:?}", span.span_kind);
    let duration_str = dimmed(&format_duration(duration), use_color);

    let mut info_parts = Vec::new();
    let scope_name = span.instrumentation_scope.name();
    if !scope_name.is_empty() {
        info_parts.push(dimmed(scope_name, use_color));
    }
    info_parts.push(name_str);
    info_parts.push(kind_str);
    info_parts.push(duration_str);
    let info_str = info_parts.join(", ");

    let line = format!("{time_str} {tag} {info_str}{attrs_str}");
    writer.write_line(&line);

    // Print events
    for event in span.events.iter() {
        let event_name = if use_color {
            event
                .name
                .if_supports_color(Stdout, |s| s.magenta())
                .to_string()
        } else {
            event.name.to_string()
        };
        let event_attrs = format_key_values(&event.attributes, use_color);
        let line = if event_attrs.is_empty() {
            format!("  • {event_name}")
        } else {
            let event_attrs = event_attrs.trim_start_matches(", ");
            format!("  • {event_name}, {event_attrs}")
        };
        writer.write_line(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::SharedWriter;
    use opentelemetry::InstrumentationScope;
    use opentelemetry::KeyValue;
    use opentelemetry::trace::{SpanContext, SpanId, SpanKind, TraceFlags, TraceId, TraceState};
    use opentelemetry_sdk::trace::{SpanData, SpanEvents, SpanLinks};
    use std::borrow::Cow;
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    struct TestBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for TestBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn create_test_writer() -> (SharedWriter, Arc<Mutex<Vec<u8>>>) {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = SharedWriter::custom(TestBuffer(buffer.clone()));
        (writer, buffer)
    }

    fn get_output(buffer: &Arc<Mutex<Vec<u8>>>) -> String {
        let raw = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
        // Remove timestamp prefix for stable assertions
        raw.lines()
            .map(|line| {
                if line.len() > 12 && line.chars().nth(2) == Some(':') {
                    &line[12..]
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn create_span_context() -> SpanContext {
        SpanContext::new(
            TraceId::from_hex("00000000000000000000000000000001").unwrap(),
            SpanId::from_hex("0000000000000001").unwrap(),
            TraceFlags::SAMPLED,
            false,
            TraceState::default(),
        )
    }

    fn create_test_span(status: Status) -> SpanData {
        SpanData {
            span_context: create_span_context(),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: Cow::Borrowed("test-span"),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(100),
            attributes: vec![KeyValue::new("key", "value")],
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status,
            instrumentation_scope: InstrumentationScope::builder("test-scope").build(),
        }
    }

    #[test]
    fn test_print_span_status_ok() {
        let (writer, buffer) = create_test_writer();
        let span = create_test_span(Status::Ok);

        print_span(&writer, &span, false);

        let output = get_output(&buffer);
        assert!(output.contains("[OK]"), "should show OK status");
        assert!(output.contains("test-span"), "should show span name");
        assert!(output.contains("test-scope"), "should show scope name");
    }

    #[test]
    fn test_print_span_status_unset() {
        let (writer, buffer) = create_test_writer();
        let span = create_test_span(Status::Unset);

        print_span(&writer, &span, false);

        let output = get_output(&buffer);
        assert!(output.contains("[UNSET]"), "should show UNSET status");
    }

    #[test]
    fn test_print_span_status_error() {
        let (writer, buffer) = create_test_writer();
        let span = create_test_span(Status::Error {
            description: Cow::Borrowed("something went wrong"),
        });

        print_span(&writer, &span, false);

        let output = get_output(&buffer);
        assert!(output.contains("[ERROR]"), "should show ERROR status");
    }

    #[test]
    fn test_print_span_with_color() {
        let (writer, buffer) = create_test_writer();
        let span = create_test_span(Status::Ok);

        print_span(&writer, &span, true);

        let output = get_output(&buffer);
        assert!(output.contains("test-span"), "should show span name");
        assert!(output.contains("OK"), "should show status");
    }
}
