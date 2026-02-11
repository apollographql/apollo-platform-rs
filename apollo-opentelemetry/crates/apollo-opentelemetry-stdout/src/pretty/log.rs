//! Pretty formatting for log records.

use std::time::SystemTime;

use opentelemetry::logs::Severity;
use opentelemetry::{InstrumentationScope, Key};
use opentelemetry_sdk::logs::SdkLogRecord;
use owo_colors::Style;

use crate::pretty::{dimmed, format_any_value, format_system_time, styled};
use crate::writer::SharedWriter;

pub(crate) fn print_log_record(
    writer: &SharedWriter,
    record: &SdkLogRecord,
    scope: &InstrumentationScope,
    use_color: bool,
) {
    let message = record.body().map(format_any_value).unwrap_or_default();
    let scope_name = scope.name();
    let target = record.target().map(|t| t.to_string()).unwrap_or_default();

    let attrs: Vec<(Key, String)> = record
        .attributes_iter()
        .map(|(k, v)| (k.clone(), format_any_value(v)))
        .collect();

    let time_str = dimmed(&format_system_time(SystemTime::now()), use_color);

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
    let level_str = styled(&level_tag, level_style, use_color);

    let attrs_str = format_log_attributes(&attrs, use_color);

    // Build the output: <time> [LEVEL] <scope?>, <target>, <message>, <attrs>
    let mut parts = Vec::new();
    if !scope_name.is_empty() {
        parts.push(dimmed(scope_name, use_color));
    }
    if !target.is_empty() {
        parts.push(dimmed(&target, use_color));
    }
    parts.push(message);

    let info_str = parts.join(", ");
    let line = format!("{time_str} {level_str} {info_str}{attrs_str}");
    writer.write_line(&line);
}

fn format_log_attributes(attrs: &[(Key, String)], use_color: bool) -> String {
    use owo_colors::OwoColorize;
    use owo_colors::Stream::Stdout;

    if attrs.is_empty() {
        return String::new();
    }

    let formatted: Vec<String> = attrs
        .iter()
        .map(|(k, v)| {
            let key = if use_color {
                k.as_str()
                    .if_supports_color(Stdout, |s| s.yellow())
                    .to_string()
            } else {
                k.to_string()
            };
            format!("{key}={v}")
        })
        .collect();

    format!(", {}", formatted.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use insta::assert_snapshot;

    #[test]
    fn test_format_log_attributes_empty() {
        assert_snapshot!(format_log_attributes(&[], false), @"");
    }

    #[test]
    fn test_format_log_attributes_single() {
        let attrs = vec![(Key::new("key"), "value".to_string())];
        assert_snapshot!(format_log_attributes(&attrs, false), @", key=value");
    }

    #[test]
    fn test_format_log_attributes_multiple() {
        let attrs = vec![
            (Key::new("a"), "1".to_string()),
            (Key::new("b"), "2".to_string()),
        ];
        assert_snapshot!(format_log_attributes(&attrs, false), @", a=1, b=2");
    }

    #[test]
    fn test_format_log_attributes_with_color() {
        let attrs = vec![(Key::new("env"), "prod".to_string())];
        let result = format_log_attributes(&attrs, true);
        assert!(result.contains("env=prod"), "should contain key=value");
    }
}
