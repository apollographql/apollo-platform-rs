//! Pretty formatting for spans.

use opentelemetry::trace::Status;
use opentelemetry_sdk::trace::SpanData;
use owo_colors::Stream::Stdout;
use owo_colors::{OwoColorize, Style};

use super::{dimmed, format_duration, format_key_values, format_system_time, styled};
use crate::writer::SharedWriter;

/// Print a span in pretty format.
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
    if let Ok(mut guard) = writer.lock() {
        let _ = writeln!(guard, "{line}");
    }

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
        if let Ok(mut guard) = writer.lock() {
            let _ = writeln!(guard, "{line}");
        }
    }
}
