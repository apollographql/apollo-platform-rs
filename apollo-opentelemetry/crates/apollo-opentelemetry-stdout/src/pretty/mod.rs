//! Pretty formatting utilities for telemetry output.

pub mod log;
pub mod metric;
pub mod span;

use std::time::{Duration, SystemTime};

use opentelemetry::KeyValue;
#[cfg(feature = "logs")]
use opentelemetry::logs::AnyValue;
use owo_colors::Stream::Stdout;
use owo_colors::{OwoColorize, Style};

/// Format an OTel AnyValue as a string.
#[cfg(feature = "logs")]
pub(crate) fn format_any_value(value: &AnyValue) -> String {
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

/// Format a duration in a human-readable way.
pub(crate) fn format_duration(duration: Duration) -> String {
    let micros = duration.as_micros();
    if micros < 1000 {
        format!("{micros}µs")
    } else if micros < 1_000_000 {
        format!("{:.2}ms", micros as f64 / 1000.0)
    } else {
        format!("{:.2}s", duration.as_secs_f64())
    }
}

/// Format a system time as HH:MM:SS.mmm.
pub(crate) fn format_system_time(time: SystemTime) -> String {
    let duration = time
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();
    let millis = duration.subsec_millis();

    let hours = (secs / 3600) % 24;
    let minutes = (secs / 60) % 60;
    let seconds = secs % 60;

    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// Format a key-value pair list as a string.
pub(crate) fn format_key_values(attrs: &[KeyValue], use_color: bool) -> String {
    if attrs.is_empty() {
        return String::new();
    }

    let formatted: Vec<String> = attrs
        .iter()
        .map(|kv| {
            let key = if use_color {
                kv.key
                    .as_str()
                    .if_supports_color(Stdout, |s| s.yellow())
                    .to_string()
            } else {
                kv.key.to_string()
            };
            format!("{}={}", key, kv.value)
        })
        .collect();

    format!(", {}", formatted.join(", "))
}

/// Apply dimmed style if color is enabled.
pub(crate) fn dimmed(text: &str, use_color: bool) -> String {
    if use_color {
        text.if_supports_color(Stdout, |s| s.dimmed()).to_string()
    } else {
        text.to_string()
    }
}

/// Apply a style if color is enabled.
pub(crate) fn styled(text: &str, style: Style, use_color: bool) -> String {
    if use_color {
        text.if_supports_color(Stdout, |s| s.style(style))
            .to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insta::assert_snapshot;

    #[test]
    fn format_duration() {
        // Microseconds
        assert_snapshot!(super::format_duration(Duration::from_micros(500)), @"500µs");

        // Milliseconds
        assert_snapshot!(super::format_duration(Duration::from_micros(1500)), @"1.50ms");

        // Seconds
        assert_snapshot!(super::format_duration(Duration::from_secs(2)), @"2.00s");
    }

    #[test]
    fn format_system_time() {
        let time = std::time::UNIX_EPOCH
            + Duration::from_secs(12 * 3600 + 34 * 60 + 56)
            + Duration::from_millis(789);
        assert_snapshot!(super::format_system_time(time), @"12:34:56.789");
    }

    #[test]
    fn format_key_values() {
        // Empty
        assert_snapshot!(super::format_key_values(&[], false), @"");

        // Single
        let attrs = vec![KeyValue::new("key", "value")];
        assert_snapshot!(super::format_key_values(&attrs, false), @", key=value");

        // Multiple
        let attrs = vec![
            KeyValue::new("http.method", "GET"),
            KeyValue::new("http.status", 200),
        ];
        assert_snapshot!(super::format_key_values(&attrs, false), @", http.method=GET, http.status=200");
    }
}
