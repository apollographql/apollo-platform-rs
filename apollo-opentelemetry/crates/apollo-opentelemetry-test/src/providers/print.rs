//! Unified telemetry printing for spans and logs.

use std::io::{IsTerminal, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use opentelemetry::logs::{AnyValue, Severity};
use opentelemetry::trace::{Event, SpanKind, Status};
use opentelemetry::{InstrumentationScope, Key, KeyValue};
use opentelemetry_sdk::logs::SdkLogRecord;
use opentelemetry_sdk::trace::SpanData;
use owo_colors::Stream::Stdout;
use owo_colors::{OwoColorize, Style};

/// A writer that can be shared across threads.
pub(crate) type SharedWriter = Arc<Mutex<dyn Write + Send>>;

/// Format an OTel AnyValue as a string.
fn format_any_value(value: &AnyValue) -> String {
    match value {
        AnyValue::Int(i) => i.to_string(),
        AnyValue::Double(d) => d.to_string(),
        AnyValue::String(s) => s.to_string(),
        AnyValue::Boolean(b) => b.to_string(),
        AnyValue::Bytes(b) => format!("{:?}", b),
        AnyValue::ListAny(list) => {
            let items: Vec<String> = list.iter().map(format_any_value).collect();
            format!("[{}]", items.join(", "))
        }
        AnyValue::Map(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}={}", k, format_any_value(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        _ => format!("{:?}", value),
    }
}

/// Span-specific telemetry data.
pub(crate) struct SpanInfo<'a> {
    pub span_kind: SpanKind,
    pub status: &'a Status,
    pub duration: Duration,
    pub events: &'a [Event],
}

/// Print a span to the given writer.
fn print_span_telemetry(
    writer: &SharedWriter,
    time: SystemTime,
    name: &str,
    scope: &str,
    attributes: Attributes<'_>,
    info: SpanInfo<'_>,
    use_color: bool,
) {
    let time_str = format_system_time(time);
    let time_str = if use_color {
        time_str
            .if_supports_color(Stdout, |s| s.dimmed())
            .to_string()
    } else {
        time_str
    };
    let attrs_str = format_attributes(attributes, use_color);

    print_span_line(
        writer,
        &time_str,
        scope,
        name,
        info.span_kind,
        info.status,
        info.duration,
        &attrs_str,
        use_color,
    );
    print_span_events(writer, info.events, use_color);
}

#[allow(clippy::too_many_arguments)]
fn print_span_line(
    writer: &SharedWriter,
    time_str: &str,
    scope: &str,
    name: &str,
    span_kind: SpanKind,
    status: &Status,
    duration: Duration,
    attrs_str: &str,
    use_color: bool,
) {
    let (tag_text, tag_style) = match status {
        Status::Unset => ("UNSET", Style::new().cyan()),
        Status::Ok => ("OK", Style::new().green()),
        Status::Error { .. } => ("ERROR", Style::new().red().bold()),
    };
    let tag = format!("[{tag_text}]");
    let tag = if use_color {
        tag.if_supports_color(Stdout, |s| s.style(tag_style))
            .to_string()
    } else {
        tag
    };

    let name_str = if use_color {
        name.if_supports_color(Stdout, |s| s.bold()).to_string()
    } else {
        name.to_string()
    };

    let kind_str = format!("{span_kind:?}");

    let duration_str = format_duration(duration);
    let duration_str = if use_color {
        duration_str
            .if_supports_color(Stdout, |s| s.dimmed())
            .to_string()
    } else {
        duration_str
    };

    // Build info parts (scope only if non-empty)
    let mut info_parts = Vec::new();
    if !scope.is_empty() {
        let scope_str = if use_color {
            scope.if_supports_color(Stdout, |s| s.dimmed()).to_string()
        } else {
            scope.to_string()
        };
        info_parts.push(scope_str);
    }
    info_parts.push(name_str);
    info_parts.push(kind_str);
    info_parts.push(duration_str);
    let info_str = info_parts.join(", ");

    let line = format!("{time_str} {tag} {info_str}{attrs_str}");
    let mut guard = writer.lock().expect("writer lock poisoned");
    writeln!(guard, "{line}").expect("write failed");
}

fn print_span_events(writer: &SharedWriter, events: &[Event], use_color: bool) {
    for event in events {
        let event_name = if use_color {
            event
                .name
                .if_supports_color(Stdout, |s| s.magenta())
                .to_string()
        } else {
            event.name.to_string()
        };
        let event_attrs = format_attributes(Attributes::KeyValue(&event.attributes), use_color);
        let line = if event_attrs.is_empty() {
            format!("  • {event_name}")
        } else {
            // Remove leading ", " from attrs
            let event_attrs = event_attrs.trim_start_matches(", ");
            format!("  • {event_name}, {event_attrs}")
        };
        let mut guard = writer.lock().expect("writer lock poisoned");
        writeln!(guard, "{line}").expect("write failed");
    }
}

/// Attributes can come from different sources.
pub(crate) enum Attributes<'a> {
    KeyValue(&'a [KeyValue]),
    LogRecord(Vec<(Key, String)>),
}

fn format_attributes(attributes: Attributes<'_>, use_color: bool) -> String {
    let pairs: Vec<(String, String)> = match attributes {
        Attributes::KeyValue(kvs) => kvs
            .iter()
            .map(|kv| (kv.key.to_string(), kv.value.to_string()))
            .collect(),
        Attributes::LogRecord(attrs) => {
            attrs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
        }
    };

    if pairs.is_empty() {
        return String::new();
    }

    let formatted: Vec<String> = pairs
        .iter()
        .map(|(k, v)| {
            let key = if use_color {
                k.if_supports_color(Stdout, |s| s.yellow()).to_string()
            } else {
                k.clone()
            };
            format!("{key}={v}")
        })
        .collect();

    format!(", {}", formatted.join(", "))
}

fn format_duration(duration: Duration) -> String {
    let micros = duration.as_micros();
    if micros < 1000 {
        format!("{micros}µs")
    } else if micros < 1_000_000 {
        format!("{:.2}ms", micros as f64 / 1000.0)
    } else {
        format!("{:.2}s", duration.as_secs_f64())
    }
}

fn format_system_time(time: SystemTime) -> String {
    let duration = time
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();
    let millis = duration.subsec_millis();

    // Format as HH:MM:SS.mmm
    let hours = (secs / 3600) % 24;
    let minutes = (secs / 60) % 60;
    let seconds = secs % 60;

    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// Convenience function to print a span to the given writer.
pub(crate) fn print_span(writer: &SharedWriter, span: &SpanData) {
    let use_color = std::io::stdout().is_terminal();
    let duration = span
        .end_time
        .duration_since(span.start_time)
        .unwrap_or_default();

    print_span_telemetry(
        writer,
        span.end_time,
        &span.name,
        span.instrumentation_scope.name(),
        Attributes::KeyValue(&span.attributes),
        SpanInfo {
            span_kind: span.span_kind.clone(),
            status: &span.status,
            duration,
            events: &span.events,
        },
        use_color,
    );
}

/// Convenience function to print an OTel log record to the given writer.
pub(crate) fn print_log_record(
    writer: &SharedWriter,
    record: &SdkLogRecord,
    scope: &InstrumentationScope,
) {
    let use_color = std::io::stdout().is_terminal();
    let message = record.body().map(format_any_value).unwrap_or_default();
    let scope_name = scope.name();
    let target = record.target().map(|t| t.to_string()).unwrap_or_default();

    let attrs: Vec<(Key, String)> = record
        .attributes_iter()
        .map(|(k, v)| (k.clone(), format_any_value(v)))
        .collect();

    let time_str = format_system_time(SystemTime::now());
    let time_str = if use_color {
        time_str
            .if_supports_color(Stdout, |s| s.dimmed())
            .to_string()
    } else {
        time_str
    };

    let severity = record.severity_number();
    let (level_name, level_style) = match severity {
        Some(Severity::Error | Severity::Error2 | Severity::Error3 | Severity::Error4) => {
            ("ERROR", Style::new().red().bold())
        }
        Some(Severity::Warn | Severity::Warn2 | Severity::Warn3 | Severity::Warn4) => {
            ("WARN", Style::new().yellow().bold())
        }
        Some(Severity::Info | Severity::Info2 | Severity::Info3 | Severity::Info4) => {
            ("INFO", Style::new().green())
        }
        Some(Severity::Debug | Severity::Debug2 | Severity::Debug3 | Severity::Debug4) => {
            ("DEBUG", Style::new().blue())
        }
        Some(Severity::Trace | Severity::Trace2 | Severity::Trace3 | Severity::Trace4) => {
            ("TRACE", Style::new().dimmed())
        }
        Some(Severity::Fatal | Severity::Fatal2 | Severity::Fatal3 | Severity::Fatal4) => {
            ("FATAL", Style::new().red().bold())
        }
        None => ("LOG", Style::new()),
    };
    let level_tag = format!("[{level_name}]");
    let level_str = if use_color {
        level_tag
            .if_supports_color(Stdout, |s| s.style(level_style))
            .to_string()
    } else {
        level_tag
    };

    let attrs_str = format_attributes(Attributes::LogRecord(attrs), use_color);

    // Build the output: <time> [LEVEL] <scope?>, <target>, <message>, <attrs>
    let mut parts = Vec::new();
    if !scope_name.is_empty() {
        let scope_str = if use_color {
            scope_name
                .if_supports_color(Stdout, |s| s.dimmed())
                .to_string()
        } else {
            scope_name.to_string()
        };
        parts.push(scope_str);
    }
    if !target.is_empty() {
        let target_str = if use_color {
            target.if_supports_color(Stdout, |s| s.dimmed()).to_string()
        } else {
            target
        };
        parts.push(target_str);
    }
    parts.push(message);

    let info_str = parts.join(", ");
    let line = format!("{time_str} {level_str} {info_str}{attrs_str}");
    let mut guard = writer.lock().expect("writer lock poisoned");
    writeln!(guard, "{line}").expect("write failed");
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry::logs::AnyValue;
    use opentelemetry::{Key, KeyValue};
    use std::time::{Duration, UNIX_EPOCH};

    // ===== format_any_value tests =====

    #[test]
    fn test_format_any_value_int() {
        assert_eq!(format_any_value(&AnyValue::Int(42)), "42");
        assert_eq!(format_any_value(&AnyValue::Int(-123)), "-123");
        assert_eq!(format_any_value(&AnyValue::Int(0)), "0");
    }

    #[test]
    fn test_format_any_value_double() {
        assert_eq!(format_any_value(&AnyValue::Double(1.5)), "1.5");
        assert_eq!(format_any_value(&AnyValue::Double(-0.5)), "-0.5");
        assert_eq!(format_any_value(&AnyValue::Double(0.0)), "0");
    }

    #[test]
    fn test_format_any_value_string() {
        assert_eq!(format_any_value(&AnyValue::String("hello".into())), "hello");
        assert_eq!(format_any_value(&AnyValue::String("".into())), "");
        assert_eq!(
            format_any_value(&AnyValue::String("with spaces".into())),
            "with spaces"
        );
    }

    #[test]
    fn test_format_any_value_boolean() {
        assert_eq!(format_any_value(&AnyValue::Boolean(true)), "true");
        assert_eq!(format_any_value(&AnyValue::Boolean(false)), "false");
    }

    #[test]
    fn test_format_any_value_bytes() {
        let bytes = vec![0x48, 0x65, 0x6c, 0x6c, 0x6f]; // "Hello"
        let result = format_any_value(&AnyValue::Bytes(bytes.into()));
        assert!(result.contains("72")); // 0x48 = 72
    }

    #[test]
    fn test_format_any_value_list() {
        let list = vec![AnyValue::Int(1), AnyValue::Int(2), AnyValue::Int(3)];
        assert_eq!(
            format_any_value(&AnyValue::ListAny(list.into())),
            "[1, 2, 3]"
        );

        let empty_list: Vec<AnyValue> = vec![];
        assert_eq!(
            format_any_value(&AnyValue::ListAny(empty_list.into())),
            "[]"
        );

        let mixed = vec![
            AnyValue::String("a".into()),
            AnyValue::Int(1),
            AnyValue::Boolean(true),
        ];
        assert_eq!(
            format_any_value(&AnyValue::ListAny(mixed.into())),
            "[a, 1, true]"
        );
    }

    #[test]
    fn test_format_any_value_map() {
        use opentelemetry::logs::AnyValue;
        use std::collections::HashMap;

        let mut map = HashMap::new();
        map.insert(Key::new("key1"), AnyValue::Int(42));
        let result = format_any_value(&AnyValue::Map(map.into()));
        assert_eq!(result, "{key1=42}");
    }

    #[test]
    fn test_format_any_value_nested_list() {
        let inner = vec![AnyValue::Int(1), AnyValue::Int(2)];
        let outer = vec![AnyValue::ListAny(inner.into()), AnyValue::Int(3)];
        assert_eq!(
            format_any_value(&AnyValue::ListAny(outer.into())),
            "[[1, 2], 3]"
        );
    }

    // ===== format_duration tests =====

    #[test]
    fn test_format_duration_microseconds() {
        assert_eq!(format_duration(Duration::from_micros(0)), "0µs");
        assert_eq!(format_duration(Duration::from_micros(1)), "1µs");
        assert_eq!(format_duration(Duration::from_micros(500)), "500µs");
        assert_eq!(format_duration(Duration::from_micros(999)), "999µs");
    }

    #[test]
    fn test_format_duration_milliseconds() {
        assert_eq!(format_duration(Duration::from_micros(1000)), "1.00ms");
        assert_eq!(format_duration(Duration::from_micros(1500)), "1.50ms");
        assert_eq!(format_duration(Duration::from_micros(12345)), "12.35ms");
        assert_eq!(format_duration(Duration::from_micros(999999)), "1000.00ms");
    }

    #[test]
    fn test_format_duration_seconds() {
        assert_eq!(format_duration(Duration::from_secs(1)), "1.00s");
        assert_eq!(format_duration(Duration::from_millis(1500)), "1.50s");
        assert_eq!(format_duration(Duration::from_secs(60)), "60.00s");
        assert_eq!(format_duration(Duration::from_secs(3661)), "3661.00s");
    }

    #[test]
    fn test_format_duration_boundary_values() {
        // Just under 1ms
        assert_eq!(format_duration(Duration::from_micros(999)), "999µs");
        // Exactly 1ms
        assert_eq!(format_duration(Duration::from_micros(1000)), "1.00ms");
        // Just under 1s
        assert_eq!(format_duration(Duration::from_micros(999_999)), "1000.00ms");
        // Exactly 1s
        assert_eq!(format_duration(Duration::from_secs(1)), "1.00s");
    }

    // ===== format_system_time tests =====

    #[test]
    fn test_format_system_time_epoch() {
        let time = UNIX_EPOCH;
        assert_eq!(format_system_time(time), "00:00:00.000");
    }

    #[test]
    fn test_format_system_time_with_millis() {
        let time = UNIX_EPOCH + Duration::from_millis(500);
        assert_eq!(format_system_time(time), "00:00:00.500");
    }

    #[test]
    fn test_format_system_time_hours_minutes_seconds() {
        // 1 hour, 30 minutes, 45 seconds
        let time = UNIX_EPOCH + Duration::from_secs(3600 + 30 * 60 + 45);
        assert_eq!(format_system_time(time), "01:30:45.000");
    }

    #[test]
    fn test_format_system_time_wraps_at_24_hours() {
        // 25 hours should wrap to 01:00:00
        let time = UNIX_EPOCH + Duration::from_secs(25 * 3600);
        assert_eq!(format_system_time(time), "01:00:00.000");
    }

    #[test]
    fn test_format_system_time_full_format() {
        // 12:34:56.789
        let time =
            UNIX_EPOCH + Duration::from_secs(12 * 3600 + 34 * 60 + 56) + Duration::from_millis(789);
        assert_eq!(format_system_time(time), "12:34:56.789");
    }

    #[test]
    fn test_format_system_time_padding() {
        // 01:02:03.004 - all single digits should be zero-padded
        let time = UNIX_EPOCH + Duration::from_secs(3600 + 2 * 60 + 3) + Duration::from_millis(4);
        assert_eq!(format_system_time(time), "01:02:03.004");
    }

    // ===== format_attributes tests =====

    #[test]
    fn test_format_attributes_empty() {
        let attrs: &[KeyValue] = &[];
        assert_eq!(format_attributes(Attributes::KeyValue(attrs), false), "");
    }

    #[test]
    fn test_format_attributes_single_keyvalue() {
        let attrs = &[KeyValue::new("key", "value")];
        assert_eq!(
            format_attributes(Attributes::KeyValue(attrs), false),
            ", key=value"
        );
    }

    #[test]
    fn test_format_attributes_multiple_keyvalues() {
        let attrs = &[KeyValue::new("name", "test"), KeyValue::new("count", 42i64)];
        let result = format_attributes(Attributes::KeyValue(attrs), false);
        assert_eq!(result, ", name=test, count=42");
    }

    #[test]
    fn test_format_attributes_log_record_empty() {
        let attrs: Vec<(Key, String)> = vec![];
        assert_eq!(format_attributes(Attributes::LogRecord(attrs), false), "");
    }

    #[test]
    fn test_format_attributes_log_record_single() {
        let attrs = vec![(Key::new("level"), "info".to_string())];
        assert_eq!(
            format_attributes(Attributes::LogRecord(attrs), false),
            ", level=info"
        );
    }

    #[test]
    fn test_format_attributes_log_record_multiple() {
        let attrs = vec![
            (Key::new("module"), "test::module".to_string()),
            (Key::new("line"), "42".to_string()),
        ];
        let result = format_attributes(Attributes::LogRecord(attrs), false);
        assert_eq!(result, ", module=test::module, line=42");
    }

    #[test]
    fn test_format_attributes_various_value_types() {
        let attrs = &[
            KeyValue::new("string", "hello"),
            KeyValue::new("int", 123i64),
            KeyValue::new("float", 1.5),
            KeyValue::new("bool", true),
        ];
        let result = format_attributes(Attributes::KeyValue(attrs), false);
        assert!(result.contains("string=hello"));
        assert!(result.contains("int=123"));
        assert!(result.contains("float=1.5"));
        assert!(result.contains("bool=true"));
    }
}
