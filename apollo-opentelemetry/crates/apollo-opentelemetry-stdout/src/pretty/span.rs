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
    use crate::test_utils::{create_test_writer, get_output};
    use insta::assert_snapshot;
    use opentelemetry::InstrumentationScope;
    use opentelemetry::KeyValue;
    use opentelemetry::trace::{SpanContext, SpanId, SpanKind, TraceFlags, TraceId, TraceState};
    use opentelemetry_sdk::trace::{SpanData, SpanEvents, SpanLinks};
    use std::borrow::Cow;
    use std::time::SystemTime;

    fn create_span_context() -> SpanContext {
        SpanContext::new(
            TraceId::from_hex("00000000000000000000000000000001").unwrap(),
            SpanId::from_hex("0000000000000001").unwrap(),
            TraceFlags::SAMPLED,
            false,
            TraceState::default(),
        )
    }

    #[test]
    fn print_span_with_all_statuses() {
        let (writer, buffer) = create_test_writer();

        // OK status
        let span = SpanData {
            span_context: create_span_context(),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Server,
            name: Cow::Borrowed("http.request"),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(100),
            attributes: vec![
                KeyValue::new("http.method", "GET"),
                KeyValue::new("http.status_code", 200),
            ],
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: Status::Ok,
            instrumentation_scope: InstrumentationScope::builder("my-service").build(),
        };
        print_span(&writer, &span, false);

        // UNSET status
        let span = SpanData {
            span_context: create_span_context(),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: Cow::Borrowed("internal.process"),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_micros(500),
            attributes: vec![],
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: InstrumentationScope::builder("").build(),
        };
        print_span(&writer, &span, false);

        // ERROR status
        let span = SpanData {
            span_context: create_span_context(),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Client,
            name: Cow::Borrowed("db.query"),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(2),
            attributes: vec![KeyValue::new("db.system", "postgresql")],
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: Status::Error {
                description: Cow::Borrowed("connection timeout"),
            },
            instrumentation_scope: InstrumentationScope::builder("db-client").build(),
        };
        print_span(&writer, &span, false);

        assert_snapshot!(get_output(&buffer), @r"
         [OK] my-service, http.request, Server, 100.00ms, http.method=GET, http.status_code=200
         [UNSET] internal.process, Internal, 500µs
         [ERROR] db-client, db.query, Client, 2.00s, db.system=postgresql
        ");
    }

    #[test]
    fn print_span_with_events() {
        let (writer, buffer) = create_test_writer();

        let mut events = SpanEvents::default();
        events.events.push(opentelemetry::trace::Event::new(
            "exception",
            SystemTime::UNIX_EPOCH,
            vec![
                KeyValue::new("exception.type", "RuntimeError"),
                KeyValue::new("exception.message", "null pointer"),
            ],
            0,
        ));
        events.events.push(opentelemetry::trace::Event::new(
            "retry",
            SystemTime::UNIX_EPOCH,
            vec![],
            0,
        ));

        let span = SpanData {
            span_context: create_span_context(),
            parent_span_id: SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: Cow::Borrowed("process"),
            start_time: SystemTime::UNIX_EPOCH,
            end_time: SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(50),
            attributes: vec![],
            dropped_attributes_count: 0,
            events,
            links: SpanLinks::default(),
            status: Status::Error {
                description: Cow::Borrowed("failed"),
            },
            instrumentation_scope: InstrumentationScope::builder("").build(),
        };
        print_span(&writer, &span, false);

        assert_snapshot!(get_output(&buffer), @r"
         [ERROR] process, Internal, 50.00ms
          • exception, exception.type=RuntimeError, exception.message=null pointer
          • retry
        ");
    }
}
